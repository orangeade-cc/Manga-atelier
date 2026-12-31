import { invoke } from '@tauri-apps/api/core'
import type { Page, ArtistParams, Panel, Recipe } from './model.ts'
import type { PromptTagToken } from './promptTags.mjs'

export function artistDefaults(): ArtistParams {
  const { model, sampler, steps, scale, strength } = JSON.parse(
    localStorage.getItem('nai-settings') ?? '{}',
  )
  return {
    model: model ?? 'nai-diffusion-5-full',
    sampler: sampler ?? 'k_euler_ancestral',
    steps: steps ?? 28,
    scale: scale ?? 5,
    strength: strength ?? 0.6,
    seed: null,
  }
}
export function bindArtist(r: Recipe): Recipe {
  return r.params ? r : { ...r, params: artistDefaults() }
}
export function library(key: string): Recipe[] {
  return JSON.parse(localStorage.getItem(key) ?? '[]')
}
export function defaultArtist() {
  return library('artists')
    .map(bindArtist)
    .find((r) => r.name === localStorage.getItem('defaultArtist'))
}
export function combined(p: Page, f: Panel) {
  const join = (...words: (string | undefined)[]) =>
    words
      .map((w) => w?.trim())
      .filter(Boolean)
      .join(', ')
  const params = p.artist?.params
  const preset = params?.quality
    ? ((
        {
          'nai-diffusion-4-full': 'no text, best quality, very aesthetic, absurdres',
          'nai-diffusion-4-curated-preview':
            'rating:general, best quality, very aesthetic, absurdres',
          'nai-diffusion-4-5-curated':
            'very aesthetic, masterpiece, no text, -0.8::feet::, rating:general',
        } as Record<string, string>
      )[params.model] ?? 'very aesthetic, masterpiece, no text')
    : ''
  return {
    prompt: join(p.artist?.prompt, p.scene, f.prompt, preset),
    negative: join(p.artist?.negative, p.scene_negative, f.negative),
    roles: f.anchors?.filter((a) => a.enabled) ?? [],
  }
}
export function weighted(
  raw: string,
  t: PromptTagToken,
  action: 'normal' | 'brace' | 'numeric' | 'remove',
  step = 0,
) {
  const start = t.groupStart ?? t.start!,
    end = t.groupEnd ?? t.end!
  const segment = raw.slice(start, end)
  const level = t.groupLevel ?? 0
  const content =
    t.groupKind === 'numeric'
      ? segment.slice(segment.indexOf('::') + 2, t.groupClosed ? -2 : undefined)
      : level
        ? segment.slice(level, -level)
        : segment
  let result = content
  if (action === 'numeric') {
    const base = Number(t.groupWeight ?? 1)
    result = Number((base + step).toFixed(2)) + '::' + content + '::'
  }
  if (action === 'brace') {
    const n = Math.max(-30, Math.min(30, (t.groupKind === 'bracket' ? -level : level) + step))
    result =
      (n < 0 ? '[' : '{').repeat(Math.abs(n)) + content + (n < 0 ? ']' : '}').repeat(Math.abs(n))
  }
  if (action === 'remove') {
    const left = raw.slice(0, start),
      right = raw.slice(end)
    return right.match(/^\s*[,，]/)
      ? left + right.replace(/^\s*[,，]\s*/, '')
      : left.replace(/[,，]\s*$/, '') + right
  }
  return raw.slice(0, start) + result + raw.slice(end)
}
const cache = new Map<string, string>()
export async function translate(terms: string[], signal: AbortSignal) {
  const missing = [...new Set(terms)].filter(
    (t) => !cache.has(t) && /[a-z]/i.test(t) && t.length <= 400,
  )
  for (let i = 0; i < missing.length; i += 8) {
    const group = missing.slice(i, i + 8)
    const body = new URLSearchParams()
    group.forEach((q) => body.append('q', q))
    signal.throwIfAborted()
    const rows = await invoke<unknown[]>('translate', {
      body: body.toString(),
    })
    signal.throwIfAborted()
    if (!Array.isArray(rows) || rows.length !== group.length) throw Error('翻译结果异常')
    rows.forEach((r, i) => {
      const text = Array.isArray(r) ? r[0] : r
      if (typeof text === 'string') cache.set(group[i], text)
    })
  }
  return terms.map((t) => cache.get(t))
}
