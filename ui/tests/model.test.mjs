import test from 'node:test'
import assert from 'node:assert/strict'
import { change, conflicts, operations, withDraft } from '../src/model.ts'
const p = {
  id: 'A',
  panels: [{ id: 'p', prompt: 'old', negative: 'n' }],
  bubbles: [{ id: 'b', text: 'first' }],
}
const base = { revision: 1, book: { pages: [p] } }
const edit = { page: 'A', id: 'b', field: 'text', value: 'manual' }
test('跨页插页和改单格不冲掉人工台词', () => {
  const remote = structuredClone(base)
  remote.book.pages.unshift({ id: 'B' })
  remote.book.pages[1].panels[0].prompt = 'agent'
  assert.deepEqual(conflicts(base, remote, [edit]), [])
  const merged = withDraft(remote.book.pages[1], [edit])
  assert.equal(merged.bubbles[0].text, 'manual')
  assert.equal(merged.panels[0].prompt, 'agent')
  assert.equal(remote.book.pages[1].bubbles[0].text, 'first')
})
test('同字段冲突可识别，内容相同无冲突', () => {
  const remote = structuredClone(base)
  remote.book.pages[0].bubbles[0].text = 'agent'
  assert.deepEqual(conflicts(base, remote, [edit]), [edit])
  remote.book.pages[0].bubbles[0].text = edit.value
  assert.deepEqual(conflicts(base, remote, [edit]), [])
})
test('连续编辑只发最后值，改回原文不发补丁', () => {
  const d = change(base, [edit], { ...edit, value: 'last' })
  assert.deepEqual(operations(d), [
    { op: 'set_bubble_text', page_id: 'A', bubble_id: 'b', text: 'last' },
  ])
  assert.deepEqual(change(base, d, { ...edit, value: 'first' }), [])
})
