import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { execFileSync } from 'node:child_process'
import { reviewed, reviewStamp, nextPage, reorder, bounds } from '../src/workspace.ts'
import { buildComicBubbleRenderModel, COMIC_BUBBLE_SHAPES } from '../src/bubbleGeometry.ts'
const root = resolve(import.meta.dirname, '../..')
const first = JSON.parse(readFileSync(join(root, 'examples/first.json'), 'utf8')).operations[0].page
test('拖页按目标上、下半区插入，保留当前页 ID', () => {
  const list = ['a', 'b', 'c', 'd'].map((id) => ({ ...first, id }))
  for (const [from, to, below, expected, before] of [
    ['a', 'd', true, 'bcda', undefined],
    ['d', 'a', false, 'dabc', 'a'],
    ['b', 'd', false, 'acbd', 'd'],
    ['d', 'a', true, 'adbc', 'b'],
  ]) {
    const r = reorder(list, from, to, below)
    assert.equal(r.next.map((p) => p.id).join(''), expected)
    assert.equal(r.op.before, before)
  }
  assert.equal(reorder(list, 'b', 'c', false), undefined)
  assert.equal(list[0].id, 'a')
})
test('待检跳过已通过和返修，画稿变化重检，候选与改词保留标记', () => {
  const p = { ...first, review: { state: 'passed', stamp: reviewStamp(first) } }
  const q = { ...first, id: 'q', review: { state: 'rework', stamp: 'x' } }
  const a = [first, p, q]
  assert.equal(nextPage(a, 0), undefined)
  assert.equal(nextPage(a, 1), first)
  assert.equal(nextPage(a, 1, 'rework'), q)
  assert.equal(
    reviewed({ ...p, mask: [{ points: [[0.5, 0.5]], size: 20, erase: false }] }),
    undefined,
  )
  assert.equal(
    reviewed({ ...p, panels: p.panels.map((f) => ({ ...f, image: 'different.png' })) }),
    undefined,
  )
  assert.equal(
    reviewed({
      ...p,
      panels: p.panels.map((f) => ({ ...f, prompt: 'edited', candidates: [{ image: 'old.png' }] })),
    }),
    'passed',
  )
  assert.equal(reviewed({ ...q, grid: 30 }), 'rework')
})
test('窄窗口仍留画布空间', () => {
  const s = bounds({ left: 420, right: 740, picks: 426, thumb: 300 }, 980, 640)
  assert.ok(s.left + s.right <= 580 && s.thumb < s.left && s.picks <= 135)
})
test('12 个气泡形状和打码检查状态经真实 CLI 写入并重开', () => {
  const scratch = mkdtempSync(join(root, 'target', 'vector-'))
  const bin = join(root, 'target', 'debug', process.platform === 'win32' ? 'manga.exe' : 'manga')
  const run = (cmd, ...args) =>
    JSON.parse(execFileSync(bin, [cmd, join(scratch, 'book'), ...args], { encoding: 'utf8' }))
  run('create', '--title', '预览')
  const operations = COMIC_BUBBLE_SHAPES.map(({ id, supportsTail }) => {
    const model = buildComicBubbleRenderModel(400, 460, 90, 110, id, 'preview', {
      enabled: true,
      tx: 600,
      ty: 720,
    })
    assert.ok(model.bodyPath.length > 10)
    assert.doesNotMatch(JSON.stringify(model), /NaN|Infinity/)
    assert.equal(Boolean(model.trailPaths || model.tailPath), supportsTail)
    const page = {
      ...first,
      id,
      bubbles: [
        {
          ...first.bubbles[0],
          style: {
            shape: id,
            bold: true,
            italic: true,
            underline: true,
            tail: true,
            size: 32,
            horizontal: false,
            color: '#000000',
            fill: '#ffffff',
            rotation: 0,
          },
        },
      ],
    }
    page.review = { state: 'passed', stamp: reviewStamp(page) }
    return { op: 'insert_page', page }
  })
  const patch = join(scratch, 'shapes.json')
  writeFileSync(patch, JSON.stringify({ base_revision: 1, message: '气泡预览', operations }))
  run('apply', '--patch', patch)
  const pages = run('inspect').book.pages
  assert.equal(pages.length, 12)
  for (const p of pages) {
    assert.equal(p.bubbles[0].style.shape, p.id)
    for (const key of ['bold', 'italic', 'underline']) assert.equal(p.bubbles[0].style[key], true)
    assert.equal(reviewed(p), 'passed')
  }
})
