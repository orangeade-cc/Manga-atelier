import { fire } from './Commands'
import { Settings } from 'lucide-react'
import { useState, useEffect } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { LibraryBig, Images, Palette, FolderOpen, Plus, Search, X } from 'lucide-react'
import * as project from './project'
import type { Opened } from './model'
import { canvas, raster } from './Finish'
import { StyleShelf } from './StyleShelf'

import { Materials } from './Materials'

type Book = { dir: string; title: string; count: number; cover?: string; stamp: number }
function recent(): Book[] {
  return JSON.parse(localStorage.getItem('shelf') ?? '[]')
}
let lastCover = '',
  lastSession = 0
export async function rememberBook(doc: Opened) {
  const { pages, title } = doc.snapshot.book
  const old = recent().find((b) => b.dir === doc.dir)
  const stamp = Date.now()
  const book = { dir: doc.dir, title, count: pages.length, stamp, cover: old?.cover }
  const store = () => {
    const list = [book, ...recent().filter((b) => b.dir !== doc.dir)]
    try {
      localStorage.setItem('shelf', JSON.stringify(list))
    } catch {
      localStorage.setItem('shelf', JSON.stringify(list.map((b) => ({ ...b, cover: undefined }))))
    }
    window.dispatchEvent(new Event('shelf-update'))
  }
  store()
  const first = pages[0]
  const key = JSON.stringify(first)
  if (lastCover === key && lastSession === doc.session) return
  lastCover = key
  lastSession = doc.session
  try {
    if (!first) {
      book.cover = undefined
      store()
      return
    }
    const art = await raster(first, doc.session)
    const ratio = Math.min(240 / art.width, 336 / art.height)
    const thumb = canvas(
      Math.max(1, Math.round(art.width * ratio)),
      Math.max(1, Math.round(art.height * ratio)),
    )
    const ctx = thumb.getContext('2d')!
    ctx.imageSmoothingQuality = 'high'
    ctx.drawImage(art, 0, 0, thumb.width, thumb.height)
    if (lastCover !== key || lastSession !== doc.session) return
    const latest = recent().find((t) => t.dir === doc.dir)
    if (!latest) return
    Object.assign(book, latest, { cover: thumb.toDataURL('image/jpeg', 0.84) })
    store()
  } catch {
    lastCover = ''
  }
}
export function Home({ create, opening }: { create: () => void; opening: boolean }) {
  const [tab, go] = useState(0),
    [books, list] = useState(recent),
    [query, search] = useState(''),
    [demo, setDemo] = useState('')
  useEffect(() => {
    const sync = () => list(recent())
    window.addEventListener('shelf-update', sync)
    invoke<string | null>('bundled_demo')
      .then((p) => setDemo(p ?? ''))
      .catch(() => {})
    return () => window.removeEventListener('shelf-update', sync)
  }, [])
  const names = ['书架', '看图器', '画师串']
  const visible = books.filter((b) => b.title.toLowerCase().includes(query.toLowerCase()))
  return (
    <div className="home">
      <nav>
        <strong>
          <img src="/icon.ico" width="30" height="30" />
          Manga Atelier
        </strong>
        {names.map((name, i) => (
          <button key={i} className={i === tab ? 'active' : ''} onClick={() => go(i)}>
            {[<LibraryBig />, <Images />, <Palette />][i]}
            {name}
          </button>
        ))}
        <button onClick={() => fire('settings')}>
          <Settings />
          设置
        </button>
        <div className="grow" />
        <button disabled={opening} onClick={() => project.open()}>
          <FolderOpen />
          打开工程
        </button>
        <button className="save" disabled={opening} onClick={create}>
          <Plus />
          新建工程
        </button>
      </nav>
      <div className="collection">
        <div className="shelfHead">
          <h1>{names[tab]}</h1>
          <div className="grow" />
          {tab === 0 && (
            <div className="find">
              <Search />
              <input
                placeholder="搜索作品"
                value={query}
                onChange={(e) => search(e.target.value)}
              />
            </div>
          )}
        </div>
        {tab === 0 ? (
          <>
            <div className="shelfMeta">
              {books.length ? '最近打开　' + books.length + ' 部' : '开始创作'}
            </div>
            <div className="books">
              {visible.map((b) => (
                <div className="volume" key={b.dir}>
                  <button
                    disabled={opening}
                    title={b.dir}
                    onClick={() => project.open(false, undefined, b.dir)}
                  >
                    <div className="binding">
                      {b.cover ? <img src={b.cover} /> : <span>{b.title}</span>}
                    </div>
                    <b>{b.title}</b>
                    <small>
                      {b.count} 页 · {new Date(b.stamp).toLocaleDateString()}
                    </small>
                  </button>
                  <button
                    title="从书架移除，保留工程文件"
                    className="forget"
                    onClick={() => {
                      const next = books.filter((q) => q.dir !== b.dir)
                      localStorage.setItem('shelf', JSON.stringify(next))
                      list(next)
                    }}
                  >
                    <X />
                  </button>
                </div>
              ))}
              {demo &&
                !books.some((b) => b.dir.toLowerCase() === demo.toLowerCase()) &&
                '雪落之前'.includes(query) && (
                  <div className="volume">
                    <button disabled={opening} onClick={() => project.open(false, undefined, demo)}>
                      <div className="binding">
                        <img src="/sample.png" onError={(e) => (e.currentTarget.hidden = true)} />
                        <span className="sampleTitle">雪落之前</span>
                      </div>
                      <b>雪落之前</b>
                      <small>示例工程 · 6 页</small>
                    </button>
                  </div>
                )}
              {!query && (
                <button className="newBook" disabled={opening} onClick={create}>
                  <Plus />
                  新建工程
                </button>
              )}
              {query && !visible.length && !('雪落之前'.includes(query) && demo) && (
                <p>没有匹配的作品</p>
              )}
            </div>
          </>
        ) : tab === 1 ? (
          <Materials />
        ) : (
          <StyleShelf />
        )}
      </div>
    </div>
  )
}
