import { test } from 'node:test'
import assert from 'node:assert/strict'
import { stack, place, top } from '../src/layers.ts'
const p = { panels: [{ id: 'a' }, { id: 'b' }], bubbles: [{ id: 'caption' }] }
test('复制画格置于气泡上方，交换层级不修改分镜顺序', () => {
  const copy = top({ ...p, panels: [...p.panels, { id: 'copy' }] }, 'copy')
  assert.deepEqual(stack(copy), ['a', 'b', 'caption', 'copy'])
  const moved = place(copy, 'copy', 1)
  assert.deepEqual(stack(moved), ['a', 'copy', 'b', 'caption'])
  assert.deepEqual(
    moved.panels.map((t) => t.id),
    ['a', 'b', 'copy'],
  )
})
test('移除对象及重复 ID 不产生幽灵图层', () => {
  assert.deepEqual(stack({ ...p, stack: ['b', 'b', 'missing', 'caption'] }), ['b', 'caption', 'a'])
})
