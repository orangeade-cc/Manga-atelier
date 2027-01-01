# Agent 离线交稿 · 版本 1

使用 `manga`。退出码 0 表示成功，标准输出为 JSON。业务失败时退出码 1，标准错误返回 error 字段。命令行参数错误由 clap 报告。路径参数指向工程目录。

| 操作 | 命令 | 效果 |
|---|---|---|
| 创建 | `create DIR --title NAME` | 要求上层目录存在且目标目录尚不存在。空书版本 1 |
| 读取 | `inspect DIR [--revision N]` | 返回 revision 和 book，省略版本读取最新版 |
| 校验 | `validate DIR` | 只读校验当前页面结构、标识与几何，不验证实际渲染、资源、模型和费用 |
| 预检 | `apply DIR --patch FILE --dry-run` | 在内存演算，返回当前版本、预期页数和涉及的页 ID |
| 提交 | `apply DIR --patch FILE` | 再次核对版本并执行整批操作，返回新版本及涉及页 ID |
| 历史 | `history DIR` | 逆序列出版本、说明与 UTC 时间。读取历史不会切换当前版本 |

工作台会轮换当前工作稿。执行修改前请使用 inspect 返回的最新 revision，不能假定前一修订号仍有快照。CLI 实际提交时保留改稿前工作稿，预检不改变历史。

## 增量返工

1. 先 inspect 最新工程。以实际阅读顺序找目标，再使用其稳定 ID，不根据标题或页码计算 ID。
2. 写 UTF-8 JSON 补丁。base_revision 填本次读取的版本，message 写改动说明，operations 是非空数组。只提交确实要变的字段。
3. 先预检，核对 changed_pages 和 page_count。正式提交后用 inspect 复核，简述涉及页面和保留内容。
4. 遇到版本冲突，重新读工程，对照原意与期间的人工作业，再构建补丁。禁止只递增 base_revision 盲重试。

## 当前操作

| op | 必需字段 | 写入范围 |
|---|---|---|
| insert_page | page | 传 before 指定插在哪个页面 ID 前，省略则追加 |
| set_panel_prompt | page_id、panel_id、prompt | 仅修改该格正面词 |
| set_panel_negative | page_id、panel_id、negative | 仅修改该格负面词 |
| set_bubble_text | page_id、bubble_id、text | 仅更新台词 |
| move_bubble | page_id、bubble_id、center、tail | 同时指定气泡中心和尾尖的绝对位置 |

页面含 id、title、正整数 width 与 height、panels 和可省略的 bubbles。画格含 id、rect、prompt 和可省略的 negative。气泡含 id、text、center、tail。页 ID 全书唯一，同一页内画格和气泡共用一个 ID 空间。坐标以页面左上为原点，水平向右、垂直向下，范围 0 到 1。rect 顺序为左、上、宽、高。当前只接收纸内矩形，允许重叠。未知字段会报错。

示例均为虚构测试内容。[首稿](../examples/first.json) 与 [返工](../examples/revise.json) 可依次运行。下面的示例则适用于返工后的版本 3。

```json
{
  "base_revision": 3,
  "message": "只调整对白位置和台词",
  "operations": [
    {"op":"move_bubble","page_id":"station","bubble_id":"dialogue","center":[0.74,0.61],"tail":[0.6,0.75]},
    {"op":"set_bubble_text","page_id":"station","bubble_id":"dialogue","text":"下一班，几点？"}
  ]
}
```

M2 增加可选画格字段 image 和 crop。image 是工程 assets 目录下单个文件名，支持 PNG、JPEG、WebP。crop 与 rect 同为归一化四元组，但相对原始素材取景，必须与 image 一起使用。参见[三页示例](../examples/storyboard.json)。字段可省略，原 M1 工程仍可读。写入图片字段后需使用新版 CLI。validate 校验名称和坐标，不核对图片文件是否在磁盘上。

旧编辑器的 .comic.json 无法直接导入。CLI 当前不会请求生图，不读取个人配置。历史版本提供只读查询，暂未提供回滚命令。


## M3a 画格图片

[示例补丁](../examples/takes.json) 可接在 storyboard.json 之后。set_panel_art 通过 page_id 和 panel_id 一次写入 selected（采用稿）与 candidates（其余候选数组）。只改文字时继续使用原来的单字段操作。清空图片时传 selected 为 null，candidates 传空数组。

每张图包含 image，可选 crop、framing。framing 为 [缩放倍数, 横向位置, 纵向位置]，默认 [1, 0.5, 0.5]。先在 crop 范围内等比铺满画格，再放大 1 到 5 倍。位置 0 到 1 表示取景框在剩余可移动范围内从左到右、从上到下的相对位置。inspect 在画格顶层返回采用稿的 image、crop、framing，空 candidates 可省略。旧版程序无法读取新增字段。

桌面导入按文件内容的 SHA-256 命名并保留原文件字节。图片先写入 assets，工程随后自动保存。撤销导入不会删除磁盘原图。CLI 补丁仍只写引用。

## M3b 页面与分镜

- replace_page 带完整 page，按 page.id 替换已有页。示例 [layout.json](../examples/layout.json) 接在 first.json 后。示例有意去掉第二格。实际返修先 inspect，保留未改内容。只改字或图继续使用专门操作。
- move_page 带 page_id 和可选 before，省略 before 移至末尾。remove_page 带 page_id，从新版本移除该页，历史版本仍可读取。
- 画格 polygon 为相对本格 rect 的归一化顶点数组，至少三个点，省略时为矩形。border 为非负整数，0 表示无框。数组后面的画格覆盖前面的画格。
- 气泡可选 style，字段见 examples/review.json。font 为系统字体名，bold、italic、underline 是可选布尔值。shape 支持旧版 oval、box、text 及下文的向量形状。size 范围 6 至 512，颜色为六位十六进制，rotation 以度为单位，仅旋转文字。tail 开关作用于支持尾巴的形状。页面结构有变化时，工作台按整页提交。旧客户端无法识别新字段。

## M3c 画风和角色

[示例](../examples/prompts.json) 接在 storyboard.json、takes.json 后。set_page_artist 传 page_id 与 artist（name、prompt、negative 三个字符串），传 null 解绑。页面可另带 scene 和 scene_negative。正负词分别按画师串、场景、画格顺序组合。同步整话时为每页发送一条 set_page_artist，放在同一份补丁中。

set_panel_anchors 传 page_id、panel_id 和完整 anchors 数组，空数组清空。每项包含格内唯一 id、enabled、center 和 role。center 是相对于画格外接矩形的归一化坐标。role 与 artist 结构相同。个人库只在添加时提供副本，角色词独立保存。停用角色保留数据并从组合预览排除。

## M4a 逐格生图

画格可选 reference 为一张角色精准参考素材文件名。选用稿和每张候选可带 generation（见 [示例](../examples/generated.json)，接在 first.json 后，需自行准备示例图片）。其中 prompt 和 negative 是组合结果，local_prompt 和 local_negative 是该格草稿，anchors 记录当时的角色词与坐标，reference 可为 null。替换、调整或交换候选时一并保留对应的 generation。历史记录不含渠道网址与密钥。离线 apply 不触发生图。

## M4b / M5 · 整页、交接与完稿

[finish.json](../examples/finish.json) 接在 first.json 后，与 revise.json 二选一。使用 replace_page 前必须保留原页仍需使用的字段。

- whole 为 true 时用 full 存独立画稿，结构同画格，rect 为 [0,0,1,1]，ID 独立。panels 仍保存逐格稿、构图与角色。guide 省略时不提交引导，示例用 0.68。page.reference 是本页默认精准参考文件名，画格可设 reference 覆盖，或设 no_reference 为 true 关闭。手动参考图需放进 assets。
- mask 和 ink 分别记录打码与普通手绘。每笔 points 是整页归一化坐标，size 是原图像素直径，erase 表示擦除。手绘可带十六进制 color。grid 为马赛克格宽，默认 14 像素。气泡可带 sticker 素材名。换图后要重新检查遮罩。
- 仅在作者明确要求生图时使用 manga generate DIR --pages station --panels wide。页 ID 可用逗号分隔。省略 --panels 提交所选页的当前生成目标，--missing 仅补空，--queue-only 不拉起桌面。命令返回入队信息，完成情况看工作台。需要把两个 exe 放在同一目录。不要在命令或工程中写密钥。
- 默认待确认。仅开启自动执行并满足工程版本、订阅余额与免费估价等条件时自动开始，带参考或引导的任务交由用户确认。不要重复提交超时任务。CLI 的 apply 和 validate 始终离线。
- manga archive DIR --dest NEW_DIR 精简另存最新版本，--notes 可附带舍弃候选的生成记录。目标需尚不存在，父目录需已存在。原目录保留完整历史。PNG 在桌面端导出。

## Preview 3 · 气泡与人工检查

- [review.json](../examples/review.json) 接 first.json 后。shape 支持 soft、oval、rounded、caption、shout、harsh、thought、ellipse-mind、polygon、concentration、strokes、double-strokes。旧 box 为旁白框，text 为独立文字。caption、box、concentration、strokes、double-strokes 及 text 不画尾巴。
- 可选 page.review 含 state（passed 或 rework）和 stamp。工作台比较当前可见内容与检查时的标记。Agent 应保留已有字段，不代替作者点通过。新页面通常省略该字段。工程内没有 review 时显示待检查。
- 更新桌面端和 CLI 时请成对替换。旧版不识别新增字段和形状名称。

## Preview 7 的图层顺序

页面可带 stack 字符串数组，按从底到顶排列该页画格、气泡和贴图的稳定 ID。缺省先按 panels 再按 bubbles。数组中不再存在的对象和重复项会忽略，缺少的对象按默认顺序补在顶部。整页生成的整张底图不参与重排。替换页面时保留原有 stack，跨类型调整图层不会改变画格编号。manga apply DIR --patch - 支持从标准输入读取 UTF-8 补丁。

### Preview 10 画师串参数
页面 artist 可选 params，示例见 examples/prompts.json。model 支持 nai-diffusion-5-full、nai-diffusion-5-curated，sampler 支持 k_euler_ancestral、k_euler、k_dpmpp_2m，steps 为 1–50 的整数，scale 为 1–10，strength 为 0–5，seed 为 u32 或 null（每张随机）。省略 params 的旧稿沿用本机默认值。不要把渠道或凭据写入工程。

### Preview 11
artist.params 可选 cfg_rescale（0–1）、quality、variety 和 resolution（原始宽高，漫画生成仍按画格选尺寸）。新增 k_dpmpp_2s_ancestral。模型新增 nai-diffusion-5-full-medium、nai-diffusion-4-5-full、nai-diffusion-4-5-curated、nai-diffusion-4-full、nai-diffusion-4-curated-preview。Medium 请求固定 14 步、Euler a、重度负面预设。V4 系列最多 6 个启用角色，V4.5 参考强度不超过 1，V4 不接受精准参考。贴图 style.size 表示宽度，范围 6–16384。普通文字仍为 6–512。

## 读取原生编辑器的当前页

打开 CPUI 编辑器后运行 `manga context`。返回最近获取焦点的窗口、工程路径、磁盘修订号 revision、会话内变动计数 generation、工程是否有未保存内容 dirty、当前页码和页数、选中对象 selected_id、缩放、总览状态及完整当前页。默认省略候选历史，按需加 `--candidates`。详见 examples/context.ps1。

接单时记录 session、page.id 和 selected_id。后续查询用 `manga context --session <id>`，并核对页和对象是否改变。关闭窗口后该会话失效。读取不写工程，不触发撤销或保存。此接口只读，磁盘上的 inspect/apply 不包含未保存的草稿。有未保存修改时先协调保存再改磁盘工程。仅原生编辑版提供此会话。

### 原生桌面版 03

同目录存在 atelier-editor.exe 时，manga generate 优先拉起它，否则沿用 manga-atelier.exe。--queue-only 仍只排队。原生编辑器空闲且无未保存改动时轮询新的磁盘修订，按稳定页面和对象 ID 重新定位。有草稿时保留草稿并报告冲突。生成请求须匹配当前修订，自动处理免费任务的选项默认关闭。详见 native-lab/CPUI-03.md。
