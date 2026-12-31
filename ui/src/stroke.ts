import type { Stroke } from './model'
export function paint(ctx: CanvasRenderingContext2D, stroke: Stroke) {
  const { width: w, height: h } = ctx.canvas
  ctx.save()
  ctx.globalCompositeOperation = stroke.erase ? 'destination-out' : 'source-over'
  ctx.strokeStyle = ctx.fillStyle = stroke.color ?? '#000000'
  ctx.lineWidth = stroke.size
  ctx.lineJoin = ctx.lineCap = 'round'
  const [x, y] = stroke.points[0]
  ctx.beginPath()
  ctx.arc(x * w, y * h, stroke.size / 2, 0, Math.PI * 2)
  ctx.fill()
  ctx.beginPath()
  ctx.moveTo(x * w, y * h)
  for (const [u, v] of stroke.points) ctx.lineTo(u * w, v * h)
  ctx.stroke()
  ctx.restore()
}
