import { serialized, targets, type Page } from './model.ts'
// 只比较成稿上看得见的内容。候选、提示词和页序不会使已通过的页失效。
export function reviewStamp(p: Page) {
  const content = serialized([
    p.width,
    p.height,
    p.grid ?? 14,
    p.mask ?? [],
    p.ink ?? [],
    p.bubbles,
    ...(p.stack?.length ? [p.stack] : []),
    targets(p).map((f) => [f.image, f.crop, f.framing, f.rect, f.polygon, f.border]),
  ])
  let mark = 0
  for (let i = 0; i < content.length; i++) mark = (Math.imul(31, mark) + content.charCodeAt(i)) | 0
  return content.length + '-' + mark
}
export function reviewed(p: Page) {
  if (!p.review) return
  if (p.review.state === 'rework' || p.review.stamp === reviewStamp(p)) return p.review.state
}
export function nextPage(list: Page[], i: number, status?: 'rework') {
  for (let d = 1; d < list.length; d++) {
    const page = list[(i + d) % list.length]
    if (reviewed(page) === status) return page
  }
}
export function reorder(list: Page[], id: string, over: string, below: boolean) {
  const item = list.find((p) => p.id === id)
  if (!item || over === id) return
  const next = list.filter((p) => p !== item)
  const target = next.findIndex((p) => p.id === over)
  if (target < 0) return
  const i = target + Number(below)
  if (list[i] === item) return
  const before = next[i]?.id
  next.splice(i, 0, item)
  return { next, op: { op: 'move_page', page_id: id, before } }
}
export function initialSizes() {
  return {
    left: Math.min(235, Math.max(180, window.innerWidth * 0.14)),
    right: Math.min(470, Math.max(348, window.innerWidth * 0.28)),
    picks: 136,
    thumb: 72,
  }
}
export type Sizes = ReturnType<typeof initialSizes>
export function bounds(s: Sizes, w: number, h: number) {
  const left = Math.min(Math.max(160, s.left), Math.min(390, w - 728))
  return {
    left,
    right: Math.min(Math.max(325, s.right), Math.min(680, w - left - 400)),
    picks: Math.min(Math.max(110, s.picks), Math.max(135, h - 535)),
    thumb: Math.min(Math.max(48, s.thumb), left - 36),
  }
}
