import { ChevronsLeftRight, ChevronDown } from 'lucide-react'
import { useState, useRef, type CSSProperties } from 'react'
import { draggingBubble } from './project'

type Props = {
  label: string
  value: number
  min: number
  max: number
  step?: number
  unit?: string
  change: (v: number) => void
  editing?: boolean
}
export function Slider({
  label,
  value,
  min,
  max,
  step = 1,
  unit = '',
  change,
  editing = false,
}: Props) {
  const pinned = label === '字号'
  const [show, toggle] = useState(pinned)
  const start = useRef<{ x: number; v: number } | null>(null)
  const [draft, set] = useState<string | null>(null)
  const digits = String(step).split('.')[1]?.length ?? 0
  const limit = (v: number) =>
    Number(Math.max(min, Math.min(max, min + step * Math.round((v - min) / step))).toFixed(digits))
  const fill = (Math.min(max, Math.max(min, value)) - min) / Math.max(max - min, step)
  return (
    <div
      className={'meter' + (show ? ' showRange' : '')}
      onBlur={(e) => {
        if (!pinned && !e.currentTarget.contains(e.relatedTarget)) toggle(false)
      }}
      onKeyDown={(e) => {
        if (!pinned && e.key === 'Escape') toggle(false)
      }}
    >
      <span
        title={label}
        className="scrub"
        onPointerDown={(e) => {
          if (e.button !== 0) return
          e.currentTarget.setPointerCapture(e.pointerId)
          start.current = { x: e.clientX, v: value }
          if (editing) draggingBubble(true)
        }}
        onPointerMove={(e) => {
          if (start.current) {
            const d = (e.clientX - start.current.x) * (e.shiftKey ? 0.2 : 1)
            change(limit(start.current.v + d * step))
          }
        }}
        onLostPointerCapture={() => {
          start.current = null
          if (editing) draggingBubble(false)
        }}
      >
        <ChevronsLeftRight />
        {label}
      </span>
      <input
        type="range"
        aria-label={label}
        min={min}
        max={max}
        step={step}
        value={value}
        style={{ '--fill': fill * 100 + '%' } as CSSProperties}
        onPointerDown={(e) => {
          if (editing) {
            e.currentTarget.setPointerCapture(e.pointerId)
            draggingBubble(true)
          }
        }}
        onLostPointerCapture={() => {
          if (editing) draggingBubble(false)
        }}
        onChange={(e) => change(+e.target.value)}
      />
      <div className="readout">
        <input
          aria-label={label + '数值'}
          type="number"
          min={min}
          max={max}
          step={step}
          value={draft ?? value}
          onFocus={(e) => e.currentTarget.select()}
          onChange={(e) => set(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') e.currentTarget.blur()
            if (e.key === 'Escape') {
              e.currentTarget.value = String(value)
              e.currentTarget.blur()
            }
          }}
          onBlur={(e) => {
            const raw = e.currentTarget.valueAsNumber
            set(null)
            if (draft !== null && Number.isFinite(raw) && limit(raw) !== value) change(limit(raw))
          }}
        />
        {unit}
        <button type="button" title={label + '滑杆'} aria-expanded={show} onClick={() => toggle(!show)}>
          <ChevronDown />
        </button>
      </div>
    </div>
  )
}
