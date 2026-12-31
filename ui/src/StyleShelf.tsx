import { useState, useEffect } from 'react'
import { Plus, Search, Star, Trash2, Save, ImagePlus, Palette } from 'lucide-react'
import { ArtistOptions } from './ArtistOptions'
import { bindArtist, library, defaultArtist } from './prompts'
import type { Recipe } from './model'

const blank = { name: '', prompt: '', negative: '' }
let db: Promise<IDBDatabase> | undefined
async function cover(name: string, value?: string) {
  db ??= new Promise<IDBDatabase>((ok, no) => {
    const r = indexedDB.open('atelier-style-covers', 1)
    r.onupgradeneeded = () => r.result.createObjectStore('covers')
    r.onsuccess = () => ok(r.result)
    r.onerror = () => no(r.error)
  })
  const conn = await db
  return new Promise<string>((ok, no) => {
    const tx = conn.transaction('covers', value === undefined ? 'readonly' : 'readwrite'),
      store = tx.objectStore('covers')
    const r =
      value === undefined ? store.get(name) : value ? store.put(value, name) : store.delete(name)
    tx.oncomplete = () => ok(r.result || '')
    tx.onabort = () => no(tx.error)
  })
}
export function Cover({ name }: { name: string }) {
  const [src, set] = useState('')
  useEffect(() => {
    let alive = true
    void cover(name)
      .then((url) => {
        if (alive) set(url)
      })
      .catch(() => {})
    return () => {
      alive = false
    }
  }, [name])
  return src ? <img className="styleThumb" src={src} alt="" /> : <Palette />
}
async function thumbnail(file: File) {
  const img = await createImageBitmap(file)
  const el = document.createElement('canvas'),
    ratio = Math.min(1, 900 / Math.max(img.width, img.height))
  el.width = Math.max(1, img.width * ratio)
  el.height = Math.max(1, img.height * ratio)
  el.getContext('2d')!.drawImage(img, 0, 0, el.width, el.height)
  img.close()
  return el.toDataURL('image/webp', 0.9)
}
export function StyleShelf() {
  const [list, update] = useState(() => library('artists'))
  const [original, pick] = useState<Recipe>(defaultArtist() ?? list[0] ?? blank)
  const [draft, set] = useState(original),
    [src, preview] = useState(''),
    [query, search] = useState(''),
    [version, refresh] = useState(0)
  const [preferred, prefer] = useState(localStorage.getItem('defaultArtist') || ''),
    [notice, tell] = useState('')
  const [loading, busy] = useState(false)
  useEffect(() => {
    let alive = true
    preview('')
    if (original.name)
      void cover(original.name)
        .then((url) => {
          if (alive) preview(url)
        })
        .catch((e) => tell(String(e)))
    return () => {
      alive = false
    }
  }, [original])
  function choose(item: Recipe) {
    set(item)
    pick(item)
    tell('')
  }
  function star(name: string) {
    localStorage.setItem('defaultArtist', name)
    prefer(name)
  }
  async function save(remove = false) {
    const name = draft.name.trim()
    if (remove && !confirm('移除「' + original.name + '」？')) return
    if (!remove && name !== original.name && list.some((t) => t.name === name)) {
      tell('名称已存在')
      return
    }
    busy(true)
    try {
      const item = bindArtist({ ...draft, name })
      const next = list.filter((t) => t.name !== original.name)
      if (!remove) {
        next.unshift(item)
        await cover(name, src)
      }
      localStorage.setItem('artists', JSON.stringify(next))
      if (original.name && preferred === original.name) star(remove ? '' : name)
      update(next)
      refresh(version + 1)
      choose(remove ? (next[0] ?? blank) : item)
      if (original.name && (remove || original.name !== name)) await cover(original.name, '')
      tell(remove ? '已移除' : '已保存')
    } catch (e) {
      tell(String(e))
    } finally {
      busy(false)
    }
  }
  const hits = list.filter((t) =>
    [t.name, t.prompt, t.negative].join(' ').toLowerCase().includes(query.trim().toLowerCase()),
  )
  return (
    <div className="recipeShelf">
      <div>
        <div className="line">
          <Search />
          <input
            placeholder="搜索名称、画师或标签"
            value={query}
            onChange={(e) => search(e.target.value)}
          />
          <button
            disabled={loading}
            onClick={() => {
              choose({ ...blank })
              search('')
            }}
          >
            <Plus />
            新建
          </button>
        </div>
        <div className="recipeCards">
          {hits.map((t) => (
            <button
              key={t.name + ':' + version}
              disabled={loading}
              className={t.name === original.name ? 'active' : ''}
              onClick={() => choose(t)}
            >
              <span>
                <Cover name={t.name} />
              </span>
              <b>
                {t.name === preferred && <Star fill="#efb438" />} {t.name}
              </b>
            </button>
          ))}
          {!hits.length && <small>{list.length ? '未找到画师串' : '暂无收藏'}</small>}
        </div>
      </div>
      <div className="recipeEditor">
        <label className="recipePreview">
          {src ? <img src={src} /> : <Palette />}
          <span>
            <ImagePlus />
            {src ? '更换封面' : '添加封面'}
          </span>
          <input
            type="file"
            hidden
            disabled={loading}
            accept="image/png,image/jpeg,image/webp"
            onChange={async (e) => {
              const f = e.target.files?.[0]
              e.target.value = ''
              if (!f) return
              busy(true)
              try {
                preview(await thumbnail(f))
              } catch {
                tell('图片读取失败')
              } finally {
                busy(false)
              }
            }}
          />
        </label>
        <div className="line">
          <input
            value={draft.name}
            placeholder="画师串名称"
            onChange={(e) => set({ ...draft, name: e.target.value })}
          />
          {src && <button onClick={() => preview('')}>移除封面</button>}
        </div>
        <ArtistOptions recipe={draft} change={set} />
        <label>
          画师串正词
          <textarea
            rows={5}
            value={draft.prompt}
            onChange={(e) => set({ ...draft, prompt: e.target.value })}
          />
        </label>
        <label>
          画师串负词
          <textarea
            rows={3}
            value={draft.negative}
            onChange={(e) => set({ ...draft, negative: e.target.value })}
          />
        </label>
        <div className="line">
          <button className="save" disabled={loading || !draft.name.trim()} onClick={() => save()}>
            <Save />
            保存
          </button>
          <button
            disabled={!original.name || loading}
            onClick={() => star(preferred === original.name ? '' : original.name)}
          >
            <Star />
            {preferred && preferred === original.name ? '取消默认' : '设为默认'}
          </button>
          <small>{notice}</small>
          <div className="grow" />
          <button
            title="移出个人库"
            disabled={!original.name || loading}
            onClick={() => save(true)}
          >
            <Trash2 />
          </button>
        </div>
      </div>
    </div>
  )
}
