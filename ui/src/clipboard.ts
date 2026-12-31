import { stack } from './layers'
import { asset } from './Paper'
import { png } from './Finish'
import { uid } from './layout'
import { sticker } from './Controls'
import { layout } from './project'
import type { Bubble, Page, Panel, Point } from './model'

export type Clip = { bubbles: Bubble[]; panels: Panel[] }
const bounded = (v: number) => Math.min(1, Math.max(0, v))
export function pasteObject(p: Page, clip: Clip, at: Point, pick: (id: string) => void) {
  const first = clip.bubbles[0]
  const shift = ([x, y]: Point): Point => [
    bounded(x + at[0] - first.center[0]),
    bounded(y + at[1] - first.center[1]),
  ]
  const bubbles = clip.bubbles.map((b) => ({
    ...b,
    id: uid(),
    center: shift(b.center),
    tail: shift(b.tail),
  }))
  const panels = clip.panels.map((f) => {
    const [, , w, h] = f.rect
    const rect: Panel['rect'] = [
      Math.min(1 - w, Math.max(0, at[0] - w / 2)),
      Math.min(1 - h, Math.max(0, at[1] - h / 2)),
      w,
      h,
    ]
    return {
      ...f,
      id: uid(),
      rect,
      candidates: [],
      anchors: f.anchors?.map((a) => ({ ...a, id: uid() })),
    }
  })
  if (bubbles.length || panels.length) {
    layout({
      ...p,
      stack: [...stack(p), ...panels.map((t) => t.id), ...bubbles.map((t) => t.id)],
      bubbles: [...p.bubbles, ...bubbles],
      panels: [...p.panels, ...panels],
    })
    pick((bubbles[0] ?? panels[0]).id)
  }
}
export async function copyOriginal(session: number, name: string) {
  const data = asset(session, name).then(async (source) => {
    const img = new Image()
    img.src = source.url
    await img.decode()
    const canvas = document.createElement('canvas')
    canvas.width = source.w
    canvas.height = source.h
    canvas.getContext('2d')!.drawImage(img, 0, 0)
    return new Blob([new Uint8Array(await png(canvas))], { type: 'image/png' })
  })
  await navigator.clipboard.write([new ClipboardItem({ 'image/png': data })])
}
export async function pasteImage(
  p: Page,
  pick: (id: string) => void,
  at: Point,
  replace?: (file: File) => void,
) {
  for (const item of await navigator.clipboard.read()) {
    const mime = item.types.find((t) => t.startsWith('image/'))
    if (!mime) continue
    const file = new File([await item.getType(mime)], '剪贴板图片', { type: mime })
    if (replace) replace(file)
    else await sticker(file, p, pick, at)
    return
  }
  throw Error('剪贴板中没有图片')
}
