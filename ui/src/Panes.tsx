import { useState, useEffect, useRef } from 'react'
import { initialSizes, bounds, type Sizes } from './workspace'
export function usePanes() {
  const [size, set] = useState<Sizes>(
    () => JSON.parse(localStorage.getItem('pane-sizes') ?? 'null') ?? initialSizes(),
  )
  const [box, resize] = useState([innerWidth, innerHeight])
  useEffect(() => {
    const onResize = () => resize([innerWidth, innerHeight])
    window.addEventListener('resize', onResize)
    return () => window.removeEventListener('resize', onResize)
  }, [])
  useEffect(() => {
    const restore = () =>
      set(JSON.parse(localStorage.getItem('pane-sizes') ?? 'null') ?? initialSizes())
    window.addEventListener('layout-change', restore)
    return () => window.removeEventListener('layout-change', restore)
  }, [])
  const actual = bounds(size, box[0], box[1])
  function adjust(key: keyof Sizes, value: number) {
    const next = { ...size, [key]: bounds({ ...actual, [key]: value }, box[0], box[1])[key] }
    set(next)
    localStorage.setItem('pane-sizes', JSON.stringify(next))
  }
  function split(name: keyof Sizes, title: string) {
    return (
      <Divider
        key={name}
        name={name}
        title={title}
        value={actual[name]}
        change={(v) => adjust(name, v)}
      />
    )
  }
  return { size: actual, split }
}
function Divider({
  name,
  title,
  value,
  change,
}: {
  name: keyof Sizes
  title: string
  value: number
  change: (n: number) => void
}) {
  const start = useRef<number | null>(null)
  const vertical = name === 'left' || name === 'right'
  const sign = name === 'left' || name === 'thumb' ? 1 : -1
  return (
    <div
      className={'divider ' + name}
      title={title}
      role="separator"
      aria-valuenow={value}
      aria-label={title}
      aria-orientation={vertical ? 'vertical' : 'horizontal'}
      tabIndex={0}
      onDoubleClick={() => change(initialSizes()[name])}
      onKeyDown={(e) => {
        const d = vertical ? { ArrowLeft: -1, ArrowRight: 1 } : { ArrowUp: -1, ArrowDown: 1 }
        const n = d[e.key as keyof typeof d]
        if (n) {
          e.preventDefault()
          e.stopPropagation()
          change(value + n * sign * 8)
        }
      }}
      onPointerDown={(e) => {
        e.preventDefault()
        e.currentTarget.setPointerCapture(e.pointerId)
        start.current = value - sign * (vertical ? e.clientX : e.clientY)
      }}
      onPointerMove={(e) => {
        if (start.current != null)
          change(Math.round(start.current + sign * (vertical ? e.clientX : e.clientY)))
      }}
      onLostPointerCapture={() => (start.current = null)}
    />
  )
}
