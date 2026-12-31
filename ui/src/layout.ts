import type { Page, Panel, Point, Lettering, Bubble } from './model.ts'
import { COMIC_LAYOUT_TEMPLATES as library } from './templates.ts'
export type Shape = Pick<Panel, 'rect' | 'polygon' | 'border'>
export function shapes(index: number, gap: number, p: Page): Shape[] {
  return library[index]
    .buildPanels(Math.min(0.04, gap / p.width), Math.min(0.04, gap / p.height))
    .map(({ points, borderWidth }) => {
      const xs = points.map((t) => t.x),
        ys = points.map((t) => t.y)
      const x = Math.min(...xs),
        y = Math.min(...ys),
        w = Math.max(...xs) - x,
        h = Math.max(...ys) - y
      const polygon = points.map((t) => [(t.x - x) / w, (t.y - y) / h] as Point)
      return { rect: [x, y, w, h], border: borderWidth, polygon }
    })
}
export const uid = () => crypto.randomUUID()
export function newPage(prev?: Page): Page {
  const dims =
    typeof localStorage === 'undefined'
      ? [832, 1216]
      : JSON.parse(localStorage.getItem('page-dimensions') ?? '[832,1216]')
  return {
    id: uid(),
    title: '新页面',
    grid:
      typeof localStorage === 'undefined'
        ? 14
        : (JSON.parse(localStorage.getItem('ui6') ?? '{}').grid ?? 14),
    width: prev?.width ?? dims[0],
    height: prev?.height ?? dims[1],
    panels: [],
    bubbles: [],
  }
}
export function applyLayout(p: Page, items: Shape[]): Page {
  return {
    ...p,
    panels: items.map((item, i) => ({
      ...(p.panels[i] ?? { id: uid(), prompt: '', negative: '' }),
      polygon: undefined,
      border: undefined,
      ...item,
    })),
  }
}
export function style(b: Bubble, p: Page): Lettering {
  return (
    b.style ?? {
      shape: 'oval',
      size: Math.max(6, Math.min(512, Math.round(Math.min(p.width / 32, p.height / 27)))),
      horizontal: false,
      color: '#111111',
      fill: '#ffffff',
      rotation: 0,
      tail: true,
    }
  )
}
export function points(t: Shape) {
  return (
    t.polygon?.length
      ? t.polygon
      : [
          [0, 0],
          [1, 0],
          [1, 1],
          [0, 1],
        ]
  ).map(([x, y]) => [x * 100, y * 100])
}
export function split(p: Page, f: Panel, vertical: boolean): Page {
  const [x, y, w, h] = f.rect
  const gap = Math.min((vertical ? w : h) / 4, 10 / (vertical ? p.width : p.height))
  const a = (w - gap) / 2,
    b = (h - gap) / 2
  const first: Panel = { ...f, polygon: undefined, rect: vertical ? [x, y, a, h] : [x, y, w, b] }
  const next: Panel = {
    id: uid(),
    prompt: '',
    negative: '',
    rect: vertical ? [x + w - a, y, a, h] : [x, y + h - b, w, b],
  }
  return { ...p, panels: p.panels.flatMap((t) => (t.id === f.id ? [first, next] : [t])) }
}
