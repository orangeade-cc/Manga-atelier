import { useRef, useState } from 'react'
import {
  ChevronLeft,
  ChevronRight,
  Search,
  X,
  Settings,
  PanelsTopLeft,
  Keyboard,
  HardDrive,
  Palette,
  SlidersHorizontal,
  BookOpen,
  Cloud,
  Layers,
  Paintbrush,
  type LucideIcon,
} from 'lucide-react'
export const sections = [
  ['外观', Palette, '#31343a'],
  ['工作区', PanelsTopLeft, '#1488ef'],
  ['快捷键', Keyboard, '#92949b'],
  ['创作与保存', Paintbrush, '#ff9330'],
  ['创作预设', BookOpen, '#7961df'],
  ['图片缓存', HardDrive, '#8c909a'],
  ['通用', Settings, '#93959b'],
] as const
export const channels = [
  ['渠道与凭据', Cloud, '#1685f7'],
  ['默认参数', SlidersHorizontal, '#93959b'],
  ['额度与并发', Layers, '#31b85b'],
] as const
type Entries = readonly (readonly [string, LucideIcon, string])[]
function Tile({ entry, large = false }: { entry: Entries[number]; large?: boolean }) {
  const [, Icon, color] = entry
  return (
    <span className={'sysIcon ' + (large ? 'big' : '')} style={{ backgroundColor: color }}>
      <Icon strokeWidth={large ? 1.5 : 2} />
    </span>
  )
}
export function SystemHeading({ entry }: { entry: Entries[number] }) {
  return (
    <div className="sysHeading">
      <Tile entry={entry} large />
      <strong>{entry[0]}</strong>
    </div>
  )
}
export function SystemLinks({
  items,
  onSelect,
}: {
  items: number[]
  onSelect: (i: number) => void
}) {
  return (
    <div className="sysLinks">
      {items.map((i) => (
        <button key={i} onClick={() => onSelect(i)}>
          <Tile entry={sections[i]} />
          {sections[i][0]}
          <ChevronRight />
        </button>
      ))}
    </div>
  )
}
export function useNavigation(initial: number) {
  const [state, set] = useState({ trail: [initial], at: 0 })
  const go = (n: number) =>
    set((prev) =>
      prev.trail[prev.at] === n
        ? prev
        : { trail: [...prev.trail.slice(0, prev.at + 1), n], at: prev.at + 1 },
    )
  const step = (d: number) =>
    set((prev) => ({ ...prev, at: Math.min(prev.trail.length - 1, Math.max(0, prev.at + d)) }))
  return {
    go,
    step,
    current: state.trail[state.at],
    prev: state.at > 0,
    next: state.at + 1 < state.trail.length,
  }
}
export function SystemSide({
  nav,
  close,
  query,
  filter,
  clear,
  gen = false,
  channel,
}: {
  nav: ReturnType<typeof useNavigation>
  close: () => void
  query?: string
  filter?: (s: string) => void
  clear: () => void
  gen?: boolean
  channel?: () => void
}) {
  const entries = gen ? channels : sections
  const [value, type] = useState('')
  const search = query ?? value
  const order = gen ? [0, 1, 2] : [6, 0, 1, 2, 3, 4, 5]
  const keyWords = [
    '地址密钥Key账号网关官方渠道凭据',
    '模型步数采样器种子精准参考CFG',
    '自动执行免费并发额度Agent',
  ]
  const bar = useRef<HTMLDivElement>(null)
  function change(action: () => void) {
    clear()
    type('')
    action()
    bar.current?.parentElement?.querySelector('.prefMain,.settingsContent9')?.scrollTo(0, 0)
  }
  return (
    <div className={'sysSide ' + (gen ? 'settingsNav9' : 'prefNav')} ref={bar}>
      <div className="sysActions">
        <button className="close6" title="关闭设置" onClick={close}>
          <X />
        </button>
        <div className="sysArrows">
          <button title="后退" disabled={!nav.prev} onClick={() => change(() => nav.step(-1))}>
            <ChevronLeft />
          </button>
          <button title="前进" disabled={!nav.next} onClick={() => change(() => nav.step(1))}>
            <ChevronRight />
          </button>
        </div>
      </div>
      <div className="sysSearch">
        <Search />
        <input
          placeholder="搜索"
          aria-label="搜索设置"
          value={search}
          onChange={(e) => (filter ? filter(e.target.value) : type(e.target.value))}
        />
      </div>
      <div className="sysName">{gen ? '生图设置' : 'Manga Atelier'}</div>
      {order
        .filter((i) => !gen || keyWords[i].toLowerCase().includes(search.toLowerCase().trim()))
        .map((i) => (
          <button
            key={i}
            className={'sysLink ' + (nav.current === i && !query ? 'active' : '')}
            onClick={() => change(() => nav.go(i))}
          >
            <Tile entry={entries[i]} />
            {entries[i][0]}
          </button>
        ))}
      {channel && (
        <button className="sysLink gatewayLink" onClick={channel}>
          <Tile entry={channels[0]} />
          生图设置
          <ChevronRight />
        </button>
      )}
    </div>
  )
}
