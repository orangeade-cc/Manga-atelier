import { useRef, useLayoutEffect } from 'react'
import { GripHorizontal } from 'lucide-react'
export function FloatBar({ children, name }: { children: React.ReactNode; name: string }) {
  const ref = useRef<HTMLDivElement>(null)
  const start = useRef<{ x: number; y: number } | undefined>(undefined)
  function position(x: number, y: number) {
    const panel = ref.current?.parentElement
    if (!panel) return
    const rect = panel.getBoundingClientRect()
    const dx = parseFloat(panel.style.getPropertyValue('--dx')) || 0
    const dy = parseFloat(panel.style.getPropertyValue('--dy')) || 0
    const left = Math.max(0, Math.min(innerWidth - rect.width, x))
    const top = Math.max(0, Math.min(innerHeight - rect.height, y))
    panel.style.setProperty('--dx', dx + left - rect.left + 'px')
    panel.style.setProperty('--dy', dy + top - rect.top + 'px')
    panel.style.translate = 'var(--dx) var(--dy)'
  }
  useLayoutEffect(() => {
    const panel = ref.current!.parentElement!
    const last = sessionStorage.getItem('float:' + name)
    if (last) {
      const [x, y] = JSON.parse(last)
      position(x, y)
    }
    function clamp() {
      const r = panel.getBoundingClientRect()
      position(r.left, r.top)
    }
    window.addEventListener('resize', clamp)
    return () => window.removeEventListener('resize', clamp)
  }, [name])
  return (
    <div
      ref={ref}
      className="line floatBar"
      onDoubleClick={(e) => {
        if ((e.target as Element).closest('input,button')) return
        e.currentTarget.parentElement!.style.translate = ''
        e.currentTarget.parentElement!.style.removeProperty('--dx')
        e.currentTarget.parentElement!.style.removeProperty('--dy')
        sessionStorage.removeItem('float:' + name)
      }}
      onPointerDown={(e) => {
        if (e.button !== 0 || (e.target as Element).closest('input,button')) return
        const r = e.currentTarget.parentElement!.getBoundingClientRect()
        start.current = { x: e.clientX - r.left, y: e.clientY - r.top }
        e.currentTarget.setPointerCapture(e.pointerId)
      }}
      onPointerMove={(e) => {
        if (start.current) position(e.clientX - start.current.x, e.clientY - start.current.y)
      }}
      onLostPointerCapture={(e) => {
        if (!start.current) return
        start.current = undefined
        const r = e.currentTarget.parentElement!.getBoundingClientRect()
        sessionStorage.setItem('float:' + name, JSON.stringify([r.left, r.top]))
      }}
    >
      <GripHorizontal />
      {children}
    </div>
  )
}
