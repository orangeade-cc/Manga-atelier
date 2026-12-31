import { useState, useEffect } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { Bold, Italic, Underline, ChevronDown } from 'lucide-react'
import type { Lettering } from './model'
import { addFont, localFonts, cloudFonts, fontReady } from './fonts'
const common = [
  '微软雅黑',
  'Microsoft YaHei UI',
  '宋体',
  '黑体',
  '楷体',
  '仿宋',
  '等线',
  'SimSun',
  'KaiTi',
  'Arial',
  'Georgia',
]
let families: Promise<string[]> | undefined
export function FontMenu({
  style: s,
  change,
}: {
  style: Lettering
  change: (patch: Partial<Lettering>) => void
}) {
  const [loading, status] = useState('')
  const [extra, refresh] = useState(localFonts)
  const [saved, pin] = useState<string[]>(() =>
    JSON.parse(localStorage.getItem('font-pins') ?? '[]'),
  )
  async function install(source: Parameters<typeof addFont>[0]) {
    status('正在加载…')
    try {
      const font = await addFont(source)
      refresh(localFonts())
      change({ font })
      status('')
      toggle(false)
    } catch (e) {
      status('字体加载失败 · ' + String(e))
    }
  }
  const [fonts, set] = useState(common),
    [query, search] = useState(''),
    [open, toggle] = useState(false)
  useEffect(() => {
    void fontReady.then(() => refresh(localFonts()))
    families ??= invoke<string[]>('font_families').catch(() => [])
    void families.then((names) => {
      if (names.length)
        set([
          ...new Set([
            ...common.filter((f) => names.includes(f)),
            ...names.sort((a, b) => a.localeCompare(b, 'zh-CN')),
          ]),
        ])
    })
  }, [])
  return (
    <div className="typeMenu">
      <div className="line">
        <button
          className="fontChoice"
          aria-label="字体"
          aria-expanded={open}
          onClick={() => {
            search('')
            toggle(!open)
          }}
        >
          字体　<span style={{ fontFamily: s.font }}>{s.font || '系统默认'}</span>
          <ChevronDown />
        </button>
        {(
          [
            ['bold', Bold, '加粗'],
            ['italic', Italic, '倾斜'],
            ['underline', Underline, '下划线'],
          ] as const
        ).map(([key, Icon, label]) => (
          <button
            key={key}
            title={label}
            aria-pressed={!!s[key]}
            className={s[key] ? 'active' : ''}
            onClick={() => change({ [key]: !s[key] })}
          >
            <Icon />
          </button>
        ))}
      </div>
      {open && (
        <div className="fontList">
          <input
            onFocus={(e) => e.currentTarget.parentElement?.scrollIntoView({ block: 'nearest' })}
            autoFocus
            placeholder="搜索全部本机字体"
            value={query}
            onChange={(e) => search(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Escape') toggle(false)
            }}
          />
          <div>
            {[
              ...new Set([
                '',
                ...extra,
                ...saved,
                ...(s.font ? [s.font] : []),
                ...(query.trim() ? fonts : fonts.filter((t) => common.includes(t))),
              ]),
            ]
              .filter((f) => f.toLowerCase().includes(query.trim().toLowerCase()))
              .map((f) => (
                <div className="fontRow" key={f}>
                  <button
                    className={(s.font || '') === f ? 'active' : ''}
                    onClick={() => {
                      change({ font: f || undefined })
                      toggle(false)
                    }}
                  >
                    {f || '系统默认'}
                    <span style={{ fontFamily: f }}>月色 Aa</span>
                  </button>
                  {!!f && !extra.includes(f) && (
                    <button
                      title={saved.includes(f) ? '取消常用' : '加入常用'}
                      onClick={() => {
                        const next = saved.includes(f)
                          ? saved.filter((x) => x !== f)
                          : [...saved, f]
                        pin(next)
                        localStorage.setItem('font-pins', JSON.stringify(next))
                      }}
                    >
                      {saved.includes(f) ? '★' : '☆'}
                    </button>
                  )}
                </div>
              ))}
          </div>
          <label className="fontImport">
            ＋ 导入本地字体
            <input
              hidden
              type="file"
              accept=".ttf,.otf,.woff,.woff2"
              onChange={(e) => {
                const file = e.target.files?.[0]
                if (file) void install(file)
                e.target.value = ''
              }}
            />
          </label>
          <details>
            <summary>在线字体 · Google Fonts</summary>
            {(Object.keys(cloudFonts) as (keyof typeof cloudFonts)[])
              .filter((k) => !extra.includes(cloudFonts[k]))
              .map((k) => (
                <button key={k} disabled={loading === '正在加载…'} onClick={() => void install(k)}>
                  {cloudFonts[k]} <small>下载</small>
                </button>
              ))}
          </details>
          {loading && <small>{loading}</small>}
        </div>
      )}
    </div>
  )
}
