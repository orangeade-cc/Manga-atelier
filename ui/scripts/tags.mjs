// 仅转换本机公开 Tag 分片，不读取作品或应用配置。
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
const [, , root, out] = process.argv
const json = (file) => JSON.parse(readFileSync(join(root, file), 'utf8'))
const rows = Object.values(json('manifest.json').shards).flatMap((f) => json(join('shards', f)))
const clean = (s) =>
  String(s ?? '')
    .replace(/\s+/g, ' ')
    .trim()
const entries = rows
  .sort((a, b) => Number(b[4]===1)-Number(a[4]===1)||b[3] - a[3])
  .map(([key, zh, c,,nai]) => [clean(key.replaceAll('_', ' ')).toLowerCase(), clean(zh), c, Number(nai===1)].join('\t'))
writeFileSync(out, entries.join('\n'))
console.log(entries.length)
