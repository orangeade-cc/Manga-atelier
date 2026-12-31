import {
  COMIC_BUBBLE_SHAPES,
  buildComicBubbleRenderModel,
  type ComicBubbleRenderModel,
  type ComicBubbleShape,
} from './bubbleGeometry'
import type { Lettering } from './model'
export function supportsTail(shape: Lettering['shape']) {
  return COMIC_BUBBLE_SHAPES.some((t) => t.id === shape && t.supportsTail)
}
export function BubbleVector({
  model: m,
  fill,
  color,
  weight,
}: {
  model: ComicBubbleRenderModel
  fill: string
  color: string
  weight: number
}) {
  return (
    <g strokeLinejoin="round" strokeLinecap="round">
      <path d={m.bodyPath} fill={fill} stroke={m.strokeBody ? color : 'none'} strokeWidth={weight} />
      {m.tailPath && (
        <>
          <path d={m.tailPath} fill={fill} stroke={color} strokeWidth={weight} />
          <path d={m.bodyPath} fill={fill} />
        </>
      )}
      {m.trailPaths?.map((d, i) => (
        <path key={i} d={d} stroke={color} strokeWidth={weight * 0.73} fill={fill} />
      ))}
      {m.overrunLines?.map((a, i) => (
        <line key={i} {...a} stroke={color} strokeWidth={weight * 0.72} />
      ))}
      {m.radialLines?.map((a, i) => (
        <line key={i} {...a} stroke={color} strokeWidth={weight * 0.37} />
      ))}
    </g>
  )
}
const samples = COMIC_BUBBLE_SHAPES.map((t) => ({
  ...t,
  model: buildComicBubbleRenderModel(36, 22, 23, 14, t.id, t.id, {
    enabled: t.supportsTail,
    tx: 56,
    ty: 43,
  }),
}))
export function ShapePicker({
  value,
  choose,
}: {
  value?: Lettering['shape']
  choose: (s: ComicBubbleShape) => void
}) {
  return (
    <div className="shapePicker">
      {samples.map((t) => (
        <button
          title={t.label}
          key={t.id}
          aria-pressed={(value === 'box' ? 'caption' : value) === t.id}
          onClick={() => choose(t.id)}
        >
          <svg viewBox="0 0 72 48" aria-hidden>
            <BubbleVector model={t.model} color="currentColor" fill="white" weight={2.2} />
          </svg>
          <span>{t.label}</span>
        </button>
      ))}
    </div>
  )
}
