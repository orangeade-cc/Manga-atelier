import { invoke } from '@tauri-apps/api/core'

export const cloudFonts = {
  mashanzheng: '马善政毛笔楷书',
  zcoolkuaile: '站酷快乐体',
  longcang: '龙藏体',
}
const faces = new Map<string, FontFace>()
export const localFonts = () => [...faces.keys()]
const db = new Promise<IDBDatabase>((resolve, reject) => {
  const req = indexedDB.open('atelier-fonts', 1)
  req.onupgradeneeded = () => req.result.createObjectStore('fonts')
  req.onsuccess = () => resolve(req.result)
  req.onerror = () => reject(req.error)
})
async function get(name: string) {
  const store = (await db).transaction('fonts').objectStore('fonts')
  return new Promise<ArrayBuffer>((resolve, reject) => {
    const req = store.get(name)
    req.onsuccess = () => resolve(req.result)
    req.onerror = () => reject(req.error)
  })
}
async function load(name: string, data: ArrayBuffer) {
  const face = await new FontFace(name, data).load()
  const prev = faces.get(name)
  if (prev) document.fonts.delete(prev)
  document.fonts.add(face)
  faces.set(name, face)
}
export const fontReady = db
  .then(async (d) => {
    const keys = await new Promise<IDBValidKey[]>((resolve, reject) => {
      const req = d.transaction('fonts').objectStore('fonts').getAllKeys()
      req.onsuccess = () => resolve(req.result)
      req.onerror = () => reject(req.error)
    })
    await Promise.allSettled(keys.map(async (key) => load(String(key), await get(String(key)))))
  })
  .catch(() => {})
export async function addFont(source: File | keyof typeof cloudFonts) {
  const name =
    typeof source === 'string'
      ? cloudFonts[source]
      : source.name
          .replace(/\.[^.]+$/, '')
          .replace(/[^a-zA-Z0-9一-鿿 _-]/g, '')
          .trim()
          .slice(0, 54)
  if (!name || (typeof source !== 'string' && source.size > 32 * 1024 * 1024))
    throw Error('请使用 32 MB 以内的字体文件')
  const data =
    typeof source === 'string'
      ? await invoke<ArrayBuffer>('download_font', { id: source })
      : await source.arrayBuffer()
  await load(name, data)
  const d = await db
  await new Promise<void>((resolve, reject) => {
    const tx = d.transaction('fonts', 'readwrite')
    tx.oncomplete = () => resolve()
    tx.onabort = () => reject(tx.error)
    tx.objectStore('fonts').put(data, name)
  })
  return name
}
// SVG images have their own font context during PNG export.
export async function embeddedFonts(names: (string | undefined)[]) {
  await fontReady
  const styles = []
  for (const name of new Set(names)) {
    if (!name || !faces.has(name)) continue
    const data = await get(name)
    const url = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader()
      reader.onload = () => resolve(String(reader.result))
      reader.onerror = () => reject(reader.error)
      reader.readAsDataURL(new Blob([data], { type: 'font/ttf' }))
    })
    styles.push('@font-face{font-family:' + JSON.stringify(name) + ';src:url(' + url + ')}')
  }
  return styles.join('')
}
