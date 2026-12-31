import { test } from 'node:test'
import assert from 'node:assert/strict'
import { parsePromptTags } from '../src/promptTags.mjs'
import { combined, weighted, translate } from '../src/prompts.ts'
import { change, withDraft, operations } from '../src/model.ts'
test('成组权重、数值微调、移除和复位', () => {
  const raw = 'snow, 1.2::white scarf, warm gloves::, rain'
  const tags = parsePromptTags(raw)
  assert.equal(weighted(raw, tags[2], 'numeric', 0.01), 'snow, 1.21::white scarf, warm gloves::, rain')
  assert.equal(weighted(raw, tags[1], 'normal'), 'snow, white scarf, warm gloves, rain')
  assert.equal(weighted(raw, tags[1], 'remove'), 'snow, rain')
  assert.equal(weighted(raw, tags[3], 'brace', -1), 'snow, 1.2::white scarf, warm gloves::, [rain]')
})
test('画风、场景、单格和角色互不覆盖', () => {
  const artist = { name: '柔光', prompt: 'soft light', negative: 'noise' }
  const page = {
    id: 'page',
    scene: 'winter',
    scene_negative: 'summer',
    panels: [{ id: 'A', prompt: 'red scarf', negative: 'blurry' }],
  }
  const base = { book: { pages: [page] } }
  const draft = change(base, [], { field: 'artist', page: 'page', id: 'page', value: artist })
  const next = change(base, draft, {
    field: 'anchors',
    page: 'page',
    id: 'A',
    value: [{ enabled: false }],
  })
  assert.deepEqual(
    operations(next).map((op) => op.op),
    ['set_page_artist', 'set_panel_anchors'],
  )
  const p = withDraft(page, next)
  assert.deepEqual(combined(p, p.panels[0]), {
    prompt: 'soft light, winter, red scarf',
    negative: 'noise, summer, blurry',
    roles: [],
  })
  assert.equal(page.artist, undefined)
})
test('补译只请求未缓存的独立词句，结果顺序不变', async (t) => {
  const fn = t.mock.fn(async (cmd, options) => {
    assert.equal(cmd, 'translate')
    assert.deepEqual(new URLSearchParams(options.body).getAll('q'), ['winter station'])
    return [['冬日车站', 'en']]
  })
  globalThis.window = { __TAURI_INTERNALS__: { invoke: fn } }
  const signal = new AbortController().signal
  assert.deepEqual(await translate(['winter station', 'winter station'], signal), [
    '冬日车站',
    '冬日车站',
  ])
  await translate(['winter station'], signal)
  assert.equal(fn.mock.callCount(), 1)
})
