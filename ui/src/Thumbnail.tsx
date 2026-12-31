import { useRef, useEffect, useState } from 'react'
import { Paper } from './Paper'
import type { Page } from './model'
export function Thumbnail({ page, session }: { page: Page; session: number }) {
  const ref = useRef<HTMLDivElement>(null)
  const [visible, set] = useState(false)
  useEffect(() => {
    const el = ref.current!
    const observer = new IntersectionObserver(([entry]) => set(entry.isIntersecting), {
      root: el.closest('.scroll'),
      rootMargin: '300px 0px',
    })
    observer.observe(el)
    return () => observer.disconnect()
  }, [])
  return (
    <div
      ref={ref}
      className="thumbBox"
      style={{ width: 'var(--thumb)', flex: 'none', aspectRatio: page.width + '/' + page.height }}
    >
      {visible && <Paper page={page} session={session} mini />}
    </div>
  )
}
