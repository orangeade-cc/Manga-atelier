// NAI Atelier · https://github.com/HelloQun54321/nai-atelier · services/promptTags.d.mts · AGPL-3.0 (LICENSE)
export interface PromptTagToken {
  id: string;
  displayTag: string;
  lookupTag: string;
  /** 原文带有显式 artist: 前缀时为 true，用于跳过画师名机翻。 */
  artistPrefix?: boolean;
  start?: number;
  end?: number;
  groupId?: string;
  groupStart?: number;
  groupEnd?: number;
  groupWeight?: string;
  groupKind?: 'numeric' | 'brace' | 'bracket';
  groupLevel?: number;
  /** 数值权重是否已有结尾 ::；仅 numeric 组设置，false 表示原文尚未闭合。 */
  groupClosed?: boolean;
  groupEdge?: 'open' | 'close' | 'both';
}

export function parsePromptTags(prompt: string): PromptTagToken[];
