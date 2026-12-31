import type { Page } from './model.ts'
export function stack(p: Page) {
  const base = [...p.panels.map((f) => f.id), ...p.bubbles.map((b) => b.id)]
  const known = new Set(base)
  const order = (p.stack ?? []).filter((id) => known.delete(id))
  return [...order, ...known]
}
export function place(p: Page, id: string, index: number) {
  const list = stack(p)
  const current = list.indexOf(id)
  if (current < 0) return p
  list.splice(current, 1)
  list.splice(index, 0, id)
  return { ...p, stack: list }
}
export function top(p: Page, id: string) {
  return place(p, id, stack(p).length - 1)
}
