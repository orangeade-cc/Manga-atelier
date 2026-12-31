import type { ArtistParams, Recipe } from './model'
import { bindArtist } from './prompts'
import { modelNames, medium } from './generation'
import { useState, useEffect } from 'react'
import { invoke } from '@tauri-apps/api/core'

export function ModelSelect({ model, change }: { model: string; change: (m: string) => void }) {
  const [ids, set] = useState<string[]>(() =>
    JSON.parse(localStorage.getItem('nai-models') ?? '[]'),
  )
  useEffect(() => {
    const sync = () => set(JSON.parse(localStorage.getItem('nai-models') ?? '[]'))
    window.addEventListener('models-updated', sync)
    return () => window.removeEventListener('models-updated', sync)
  }, [])
  return (
    <select
      aria-label="生图模型"
      value={model}
      onFocus={() => set(JSON.parse(localStorage.getItem('nai-models') ?? '[]'))}
      onChange={(e) => change(e.target.value)}
    >
      {[...new Set([...ids, ...Object.keys(modelNames)])].map((id) => (
        <option key={id} value={id} disabled={!modelNames[id]}>
          {modelNames[id] ?? id + ' · 暂未适配'}
        </option>
      ))}
    </select>
  )
}
export function ModelSync() {
  const [busy, set] = useState(false)
  const [message, show] = useState('')
  return (
    <div className="credentialActions">
      <small>{message}</small>
      <button
        disabled={busy}
        onClick={async () => {
          set(true)
          try {
            const ids = await invoke<string[]>('discover_models')
            localStorage.setItem('nai-models', JSON.stringify(ids))
            window.dispatchEvent(new Event('models-updated'))
            show('已获取 ' + ids.length + ' 个模型')
          } catch {
            show('刷新失败，已保留本地列表')
          } finally {
            set(false)
          }
        }}
      >
        {busy ? '正在获取…' : '从 NovelAI 更新模型'}
      </button>
    </div>
  )
}

export function ArtistOptions({ recipe, change }: { recipe: Recipe; change: (r: Recipe) => void }) {
  const stored = bindArtist(recipe).params!
  const fixed = stored.model === medium
  const params = fixed
    ? { ...stored, steps: 14, sampler: 'k_euler_ancestral', cfg_rescale: 0 }
    : stored
  const update = (patch: Partial<ArtistParams>) =>
    change({ ...recipe, params: { ...stored, ...patch } })
  return (
    <details className="artistOptions">
      <summary>
        {modelNames[params.model] ?? params.model} · {params.steps} 步 · CFG {params.scale}
      </summary>
      <div>
        <label>
          模型
          <ModelSelect
            model={params.model}
            change={(model) =>
              update({
                model,
                strength: model.startsWith('nai-diffusion-4-')
                  ? Math.min(1, params.strength)
                  : params.strength,
              })
            }
          />
        </label>
        <label>
          采样器
          <select
            disabled={fixed}
            value={params.sampler}
            onChange={(e) => update({ sampler: e.target.value })}
          >
            <option value="k_euler_ancestral">Euler a</option>
            <option value="k_euler">Euler</option>
            <option value="k_dpmpp_2s_ancestral">DPM++ 2S a</option>
            <option value="k_dpmpp_2m">DPM++ 2M</option>
          </select>
        </label>
        {(['steps', 'scale', 'strength', 'seed', 'cfg_rescale'] as const).map((key, i) => (
          <label key={key}>
            {['步数', 'CFG', '参考强度', 'Seed', 'CFG Rescale'][i]}
            <input
              disabled={fixed && (key === 'cfg_rescale' || key === 'steps')}
              type="number"
              placeholder="随机"
              min={[1, 1, 0, 0, 0][i]}
              max={[50, 10, params.model.startsWith('nai-diffusion-4-') ? 1 : 5, 4294967295, 1][i]}
              step={[1, 0.1, 0.05, 1, 0.01][i]}
              key={String(params[key])}
              defaultValue={params[key] ?? (key === 'seed' ? '' : 0)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') e.currentTarget.blur()
              }}
              onBlur={(e) => {
                const input = e.currentTarget
                if (input.value === '' && key === 'seed' && !input.validity.badInput)
                  update({ seed: null })
                else if (input.value && input.validity.valid) update({ [key]: input.valueAsNumber })
                else input.value = String(params[key] ?? '')
              }}
            />
          </label>
        ))}
        {params.resolution && (
          <label>
            原串尺寸<span>{params.resolution.join(' × ')}</span>
          </label>
        )}
        <button
          className={params.quality ? 'active' : ''}
          aria-pressed={!!params.quality}
          onClick={() => update({ quality: !params.quality })}
        >
          质量预设 {params.quality ? '开' : '关'}
        </button>
        <button
          className={params.variety ? 'active' : ''}
          aria-pressed={!!params.variety}
          onClick={() => update({ variety: !params.variety })}
        >
          Variety+ {params.variety ? '开' : '关'}
        </button>
      </div>
    </details>
  )
}
