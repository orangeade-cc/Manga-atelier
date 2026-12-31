import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, writeFileSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { execFileSync } from 'node:child_process'
import { COMIC_LAYOUT_TEMPLATES as library } from '../src/templates.ts'
import { newPage, shapes, applyLayout, split } from '../src/layout.ts'
import { operations, pageEdit, change, withDraft } from '../src/model.ts'

test('全模板、三档间距、跨页调整与历史版本', () => {
  const root = resolve(import.meta.dirname, '../..')
  const tmp = mkdtempSync(join(root, 'target', 'layouts-'))
  const file = join(tmp, 'patch.json'),
    dir = join(tmp, 'book')
  const cli = (cmd, ...args) =>
    JSON.parse(
      execFileSync(
        join(root, 'target/debug/manga' + (process.platform === 'win32' ? '.exe' : '')),
        [cmd, dir, ...args],
        { encoding: 'utf8', maxBuffer: 20e6 },
      ),
    )
  const submit = (base_revision, operations) => {
    writeFileSync(file, JSON.stringify({ message: '模板测试', base_revision, operations }))
    return cli('apply', '--patch', file)
  }
  cli('create', '--title', '样稿')
  const pages = [0, 10, 32].flatMap((gap) =>
    library.map((t, i) => {
      const p = newPage()
      const next = applyLayout(p, shapes(i, gap, p))
      assert.equal(next.panels.length, t.panelCount, t.label)
      return next
    }),
  )
  submit(
    1,
    pages.map((page) => ({ op: 'insert_page', page })),
  )
  assert.equal(cli('validate').page_count, pages.length)
  const [p, q] = pages
  const before = cli('inspect')
  const revised = split(p, p.panels[0], true)
  const edit = { page: p.id, id: revised.panels[1].id, field: 'prompt', value: 'test' }
  const d = change(before, [pageEdit(revised)], edit)
  assert.equal(withDraft(p, d).panels[1].prompt, 'test')
  submit(2, [
    ...operations(d),
    { op: 'move_page', page_id: q.id, before: p.id },
    { op: 'remove_page', page_id: pages[2].id },
  ])
  const after = cli('inspect')
  assert.equal(after.book.pages[0].id, q.id)
  assert.equal(after.book.pages[1].panels[1].prompt, 'test')
  assert.equal(after.book.pages.length, pages.length - 1)
  assert.deepEqual(cli('inspect', '--revision', '2'), before)
})
test('模板保留图片、台词、ID 和词', () => {
  const p = JSON.parse(readFileSync(new URL('../../examples/storyboard.json', import.meta.url)))
    .operations[0].page
  const next = applyLayout(p, shapes(0, 10, p))
  for (const key of ['image', 'prompt', 'id', 'negative', 'crop'])
    assert.deepEqual(next.panels[0][key], p.panels[0][key])
  assert.deepEqual(next.bubbles, p.bubbles)
})
