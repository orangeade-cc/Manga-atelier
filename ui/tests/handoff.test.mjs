// 在 Node 中用实际 CLI 替换桌面 IPC 传输层，覆盖工作台状态与落盘之间的交接。
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { execFileSync } from 'node:child_process'
import { art, adopt, viewport } from '../src/model.ts'
import * as project from '../src/project.ts'

test('工作台与 CLI 跨进程交接、冲突、重开', async () => {
  const root = resolve(import.meta.dirname, '../..')
  const scratch = mkdtempSync(join(root, 'target', 'handoff-'))
  const dir = join(scratch, '工作台')
  const bin = join(root, 'target', 'debug', process.platform === 'win32' ? 'manga.exe' : 'manga')
  const cli = (cmd, ...args) => JSON.parse(execFileSync(bin, [cmd, dir, ...args], { encoding: 'utf8' }))
  const apply = (patch) => {
    const file = join(scratch, 'patch.json')
    writeFileSync(file, JSON.stringify(patch))
    return cli('apply', '--patch', file)
  }
  cli('create', '--title', '交接')
  cli('apply', '--patch', join(root, 'examples', 'first.json'))
  const finish = join(root, 'examples', 'finish.json')
  cli('apply', '--patch', finish, '--dry-run')
  assert.equal(cli('inspect').revision, 2)
  globalThis.window = {
    __TAURI_INTERNALS__: {
      invoke: async (cmd, args) => {
        if (cmd === 'open_project') {
          if (args.recent) assert.equal(args.recent, dir)
          return { session: 1, dir, snapshot: cli('inspect') }
        }
        if (cmd === 'close_project') {
          assert.equal(args.session, 1)
          return
        }
        if (cmd === 'submit') return apply(args.patch)
        if (cmd === 'updates') {
          const s = cli('inspect')
          return s.revision === args.since ? null : s
        }
        throw new Error(cmd)
      },
    },
  }
  await project.open()
  const edit = { page: 'station', id: 'dialogue', field: 'text', value: '手调台词' }
  project.edit(edit)
  cli('apply', '--patch', join(root, 'examples', 'revise.json'))
  await project.refresh()
  assert.equal(project.view().active.snapshot.book.pages[1].id, 'station')
  assert.deepEqual(project.view().draft, [edit])
  assert.equal(await project.save(), true)
  assert.equal(cli('inspect').book.pages[1].bubbles[0].text, edit.value)
  project.edit({ ...edit, value: '保留这一句' })
  apply({
    message: '外部编辑',
    base_revision: 4,
    operations: [
      { op: 'set_bubble_text', page_id: 'station', bubble_id: 'dialogue', text: '外部台词' },
    ],
  })
  await project.refresh()
  assert.equal(project.view().incoming.revision, 5)
  assert.equal(await project.save(), false)
  await project.leave()
  assert.ok(project.view().active, '冲突未处理时保留当前工程')
  assert.equal(cli('inspect').book.pages[1].bubbles[0].text, '外部台词')
  project.resolve(true)
  assert.equal(await project.save(), true)
  await project.open()
  assert.equal(project.view().active.snapshot.book.pages[1].bubbles[0].text, '保留这一句')
  // 首次保存未返回前接着输入，第二次保存必须包含最新文字。
  project.edit({ ...edit, value: '编辑中' })
  const writing = project.save()
  project.edit({ ...edit, value: '继续输入' })
  assert.equal(await writing, false)
  assert.equal(await project.save(), true)
  assert.equal(cli('inspect').book.pages[1].bubbles[0].text, '继续输入')
  project.edit({ ...edit, value: '返回书架前的最后一次输入' })
  await project.leave()
  assert.equal(project.view().active, undefined)
  await project.open(false, undefined, dir)
  assert.equal(project.view().active.snapshot.book.pages[1].bubbles[0].text, '返回书架前的最后一次输入')
  assert.equal(project.available('station').undo, false)
  const value = {
    selected: { image: 'a.png', framing: [2, 0.2, 0.4] },
    candidates: [{ image: 'b.jpg' }],
  }
  const artEdit = { page: 'station', id: 'wide', field: 'art', value }
  project.edit(artEdit)
  assert.ok(await project.save())
  project.edit({ ...artEdit, value: adopt(value, 0) })
  assert.ok(await project.save())
  const saved = () => art(cli('inspect').book.pages[1].panels[0])
  assert.equal(saved().selected.image, 'b.jpg')
  project.undo('station')
  assert.ok(await project.save())
  assert.deepEqual(saved().selected.framing, [2, 0.2, 0.4])
  project.undo('station', true)
  assert.ok(await project.save())
  await project.open()
  assert.equal(project.available('station').undo, false)
  assert.equal(saved().candidates[0].image, 'a.png')
  assert.equal(cli('inspect').book.pages[1].panels[0].prompt, 'snowy train station')
  const bad = { op: 'set_panel_art', page_id: 'station', panel_id: 'wide', ...value }
  for (const selected of [{ image: '../x.png' }, { image: 'a.jpg', framing: [0, 0.5, 0.5] }]) {
    assert.throws(() =>
      apply({
        message: '无效取景',
        base_revision: cli('inspect').revision,
        operations: [{ ...bad, selected }],
      }),
    )
  }
  assert.equal(saved().selected.image, 'b.jpg')
  const station = project.view().active.snapshot.book.pages[1]
  const bubble = { id: 'new', center: [0.5, 0.5], tail: [0.7, 0.7], text: '新增' }
  project.layout({ ...station, bubbles: [...station.bubbles, bubble] })
  const pending = project.save()
  project.edit({ ...edit, id: 'new', value: '已改' })
  await pending
  assert.ok(await project.save())
  assert.equal(cli('inspect').book.pages[1].bubbles[1].text, '已改')
  project.undo('station')
  project.undo('station')
  assert.ok(await project.save())
  assert.equal(cli('inspect').book.pages[1].bubbles.length, 1)
  project.undo('station', true)
  assert.ok(await project.save())
  assert.equal(cli('inspect').book.pages[1].bubbles[1].text, '新增')
  assert.deepEqual(viewport(600, 400, 1, [2, 1, 0]), {
    width: 200,
    height: 200,
    left: 400,
    top: 0,
    dx: 400,
    dy: 200,
  })
})

test('打码撤销栈独立，撤销排版保留之后画的遮罩', async () => {
  const page = { id: 'sheet', width: 832, height: 1216, panels: [], bubbles: [], title: '原始' }
  globalThis.window = {
    __TAURI_INTERNALS__: {
      invoke: async () => ({
        session: 400,
        dir: 'mock',
        snapshot: { revision: 1, book: { title: '测试', pages: [page] } },
      }),
    },
  }
  await project.open()
  project.layout({ ...page, title: '排版' })
  const value = { mask: [{ points: [[0.4, 0.5]], size: 20, erase: false }], grid: 14 }
  project.edit({ field: 'mask', page: page.id, id: page.id, value })
  const { withDraft } = await import('../src/model.ts')
  const current = () => withDraft(page, project.view().draft)
  project.undo(page.id, false, true)
  assert.equal(current().title, '排版')
  assert.equal(current().mask?.length ?? 0, 0)
  project.undo(page.id, true, true)
  project.undo(page.id)
  assert.equal(current().title, '原始')
  assert.deepEqual(current().mask, value.mask)
})

test('后台回图不抢撤销，也不被旧版式撤销覆盖', async () => {
  const p = {
    id: 'q',
    title: '版式',
    width: 832,
    height: 1216,
    panels: [{ id: 'f', rect: [0, 0, 1, 1], prompt: 'snow', image: 'old.png' }],
    bubbles: [],
  }
  globalThis.window = {
    __TAURI_INTERNALS__: {
      invoke: async () => ({
        session: 401,
        dir: 'mock',
        snapshot: { revision: 1, book: { title: '测试', pages: [p] } },
      }),
    },
  }
  await project.open()
  project.layout({ ...p, title: '新版式' })
  project.receive(p.id, 'f', { image: 'new.png' })
  project.undo(p.id)
  const { withDraft } = await import('../src/model.ts')
  const current = withDraft(p, project.view().draft)
  assert.equal(current.title, '版式')
  assert.equal(current.panels[0].candidates[0].image, 'new.png')
})
