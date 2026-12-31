export type Point = [number, number]
export type Framing = [number, number, number]
export type Generation = {
  model: string
  seed: number
  width: number
  height: number
  steps: number
  scale: number
  sampler: string
  cfg_rescale?: number
  quality?: boolean
  variety?: boolean
  prompt: string
  negative: string
  local_prompt: string
  local_negative: string
  anchors: Anchor[]
  reference: string | null
  strength: number
}
export type Take = {
  generation?: Generation
  image: string
  crop?: Panel['crop']
  framing?: Framing
}
export type Art = { selected: Take | null; candidates: Take[] }
export type ArtistParams = Pick<
  Generation,
  'model' | 'steps' | 'scale' | 'sampler' | 'strength'
> & {
  seed: number | null
  resolution?: [number, number]
  cfg_rescale?: number
  quality?: boolean
  variety?: boolean
}
export type Recipe = {
  params?: ArtistParams
  name: string
  prompt: string
  negative: string
}
export type Anchor = {
  id: string
  center: Point
  enabled: boolean
  role: Recipe
}
export type Panel = {
  no_reference?: boolean
  generation?: Generation
  reference?: string
  anchors?: Anchor[]
  polygon?: Point[]
  border?: number
  candidates?: Take[]
  framing?: Framing
  id: string
  rect: [number, number, number, number]
  prompt: string
  negative: string
  image?: string
  crop?: [number, number, number, number]
}
export type Lettering = {
  font?: string
  bold?: boolean
  italic?: boolean
  underline?: boolean
  outline?: number
  stroke?: string
  wrap?: number
  size: number
  horizontal: boolean
  shape: import('./bubbleGeometry').ComicBubbleShape | 'box' | 'text'
  color: string
  fill: string
  tail: boolean
  rotation: number
}
export type Bubble = {
  sticker?: string
  ratio?: number
  opacity?: number
  hidden?: boolean
  locked?: boolean
  style?: Lettering
  id: string
  center: Point
  tail: Point
  text: string
}
export type Stroke = {
  points: Point[]
  size: number
  erase: boolean
  color?: string
}
export type Page = {
  stack?: string[]
  review?: { state: 'passed' | 'rework'; stamp: string }
  reference?: string
  mask?: Stroke[]
  ink?: Stroke[]
  grid?: number
  full?: Panel
  whole?: boolean
  guide?: number
  artist?: Recipe
  scene?: string
  scene_negative?: string
  id: string
  title: string
  width: number
  height: number
  panels: Panel[]
  bubbles: Bubble[]
}
export type Snapshot = {
  revision: number
  book: { title: string; pages: Page[] }
}
export type Opened = { session: number; dir: string; snapshot: Snapshot }
export type Edit = { page: string; id: string } & (
  | { field: 'prompt' | 'negative' | 'text'; value: string }
  | { field: 'artist'; value: Recipe | null }
  | { field: 'anchors'; value: Anchor[] }
  | { field: 'mask'; value: { mask: Stroke[]; grid: number } }
  | { field: 'page'; value: Page }
  | { field: 'art'; value: Art }
  | { field: 'position'; value: { center: Point; tail: Point } }
)
export type Draft = Edit[]
export function target(p: Page, id: string) {
  return p.full?.id === id ? p.full : p.panels.find((f) => f.id === id)
}
export function targets(p: Page) {
  return p.whole && p.full ? [p.full] : p.panels
}
export function read(s: Snapshot, e: Edit) {
  const page = s.book.pages.find((p) => p.id === e.page)
  if (e.field === 'prompt' || e.field === 'negative') return page && target(page, e.id)?.[e.field]
  if (e.field === 'mask') return page && { mask: page.mask ?? [], grid: page.grid ?? 14 }
  if (e.field === 'artist') return page && (page.artist ?? null)
  if (e.field === 'anchors') {
    const f = page?.panels.find((t) => t.id === e.id)
    return f && (f.anchors ?? [])
  }
  if (e.field === 'page') return page
  if (e.field === 'art') {
    const panel = page && target(page, e.id)
    return panel && art(panel)
  }

  const b = page?.bubbles.find((b) => b.id === e.id)
  return e.field === 'text' ? b?.text : b && { center: b.center, tail: b.tail }
}
export function same(a: Edit, b: Edit) {
  return a.page === b.page && a.id === b.id && a.field === b.field
}
export function change(s: Snapshot, d: Draft, e: Edit) {
  if (e.field !== 'page' && d.some((i) => i.page === e.page && i.field === 'page')) {
    const page = withDraft(
      s.book.pages.find((p) => p.id === e.page)!,
      d,
    )
    return change(s, d, pageEdit(withDraft(page, [e])))
  }
  const next = d.filter((item) => (e.field === 'page' ? item.page !== e.page : !same(item, e)))
  if (JSON.stringify(read(s, e)) !== JSON.stringify(e.value)) next.push(e)
  return next
}
// Rust 序列化时字段顺序固定，JS 合并对象后字段顺序可能不同。
export function serialized(value: unknown) {
  return JSON.stringify(value, (_, v) =>
    v && typeof v === 'object' && !Array.isArray(v)
      ? Object.fromEntries(
          Object.keys(v)
            .sort()
            .filter(
              (k) =>
                !(
                  [
                    'mask',
                    'ink',
                    'candidates',
                    'polygon',
                    'anchors',
                    'scene',
                    'scene_negative',
                  ].includes(k) && v[k]?.length === 0
                ),
            )
            .map((k) => [k, v[k]]),
        )
      : v,
  )
}
export function conflicts(base: Snapshot, next: Snapshot, d: Draft) {
  return d.filter((e) => {
    const other = serialized(read(next, e))
    return other !== serialized(read(base, e)) && other !== serialized(e.value)
  })
}
export function operations(d: Draft) {
  return d.map((e) => {
    if (e.field === 'page') return { op: 'replace_page', page: e.value }
    const page_id = e.page
    if (e.field === 'mask') return { op: 'set_mask', page_id, ...e.value }
    if (e.field === 'artist') return { op: 'set_page_artist', page_id, artist: e.value }
    if (e.field === 'anchors')
      return {
        op: 'set_panel_anchors',
        page_id,
        panel_id: e.id,
        anchors: e.value,
      }
    if (e.field === 'art') return { op: 'set_panel_art', page_id, panel_id: e.id, ...e.value }
    if (e.field === 'position') return { op: 'move_bubble', page_id, bubble_id: e.id, ...e.value }
    if (e.field === 'text')
      return { op: 'set_bubble_text', page_id, bubble_id: e.id, text: e.value }
    return {
      op: 'set_panel_' + e.field,
      page_id,
      panel_id: e.id,
      [e.field]: e.value,
    }
  })
}
export function withDraft(p: Page, d: Draft): Page {
  const local = d.filter((e) => e.page === p.id)
  if (!local.length) return p
  const entire = local.find((e) => e.field === 'page')
  if (entire) return entire.value
  const view = structuredClone(p)
  for (const e of local) {
    if (e.field === 'mask') {
      Object.assign(view, e.value)
      continue
    }
    if (e.field === 'artist') {
      view.artist = e.value ?? undefined
      continue
    }
    if (e.field === 'anchors') {
      view.panels.find((f) => f.id === e.id)!.anchors = e.value
      continue
    }
    if (e.field === 'page') continue
    if (e.field === 'text' || e.field === 'position') {
      const bubble = view.bubbles.find((b) => b.id === e.id)!
      if (e.field === 'text') bubble.text = e.value
      else Object.assign(bubble, e.value)
    } else if (e.field === 'art') {
      const { selected, candidates } = e.value
      Object.assign(target(view, e.id)!, {
        generation: selected?.generation,
        image: selected?.image,
        crop: selected?.crop,
        framing: selected?.framing,
        candidates,
      })
    } else target(view, e.id)![e.field] = e.value
  }
  return view
}

export function art({ generation, image, crop, framing, candidates = [] }: Panel): Art {
  return {
    selected: image ? { image, crop, framing, generation } : null,
    candidates,
  }
}
export function adopt(a: Art, index: number): Art {
  const candidates = a.candidates.slice()
  const selected = candidates[index]
  if (!selected || !a.selected) return a
  candidates[index] = a.selected
  return { selected, candidates }
}
export function viewport(w: number, h: number, aspect: number, [z, x, y]: Framing) {
  const width = Math.min(w, h * aspect) / z,
    height = width / aspect
  const dx = Math.max(0, w - width),
    dy = Math.max(0, h - height)
  return { width, height, left: dx * x, top: dy * y, dx, dy }
}

export function pageEdit(value: Page): Edit {
  return { page: value.id, id: value.id, field: 'page', value }
}
