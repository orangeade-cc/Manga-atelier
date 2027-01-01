> 目前不推荐使用，你可能看不懂 GPT 奇怪的README，我也还没做好优化和一次完整使用。

# Manga Atelier

Manga Atelier 是一款在 Windows 上使用的 AI 漫画工作台。你可以把分镜排成漫画页，用 NovelAI 逐格或整页生图，再挑图、加对白，最后导出整话。

**已有图片也能直接开工。** 把图片拖进画格就能排版、加字和导出，这些操作不需要 NovelAI 账号。

## 从第一页开始

1. **排分镜**　在书架点「新建工程」，添加一页，从「模板」里挑一个喜欢的版式。
2. **放入画面**　拖入自己的图片，或在「画风设定」选好画风，到「分镜生图」写画面描述。第一次生图时，在右下角连接 NovelAI 官方服务或自建网关。
3. **挑图和修改**　点选画格，用 ← / → 在整页排版里切换候选图。蓝框标出的就是当前采用稿。只想重画某几格，可以在「选页 / 选格重画」里勾选。
4. **加对白**　按 B 添加气泡，双击文字修改台词，拖动尾尖指向说话人。封面标题和装饰贴图也能在「编辑」里调整。
5. **检查并导出**　用「总览」找页，用「阅读」通读整话。需要打码时切到「打码」逐页手涂，再点「导出 PNG」，原稿和打码稿会分别放进两个文件夹。

工程保存在本机，默认每 5 分钟自动保存修改。按 **Ctrl + S** 随时保存，想保留一个以后能恢复的版本，点「版本 → 保存版本」。

## 获取与使用

[下载 Windows x64 版](https://github.com/orangeade-cc/Manga-atelier/releases/tag/v0.10)，解压后打开 `atelier-editor.exe`。首次使用可以直接新建工程。

[原生前端说明](native-lab/cpu/README.md) · [旧版构建说明](docs/DEVELOPMENT.md#启动桌面版)

[使用手册](docs/GUIDE.md) · [让 AI 助手交付分镜](docs/HANDOFF.md) · [版本记录](docs/CHANGELOG.md)

## 许可与致谢

本项目使用 [AGPL-3.0](LICENSE)。部分分镜、生图和提示词功能参考或改编自 [NAI Atelier](https://github.com/HelloQun54321/nai-atelier)，气泡绘制沿用了 [FramePlanner2 的算法](LICENSE-FramePlanner2.txt)。手涂打码的操作参考了 [SD Image Sorter](https://github.com/Rinne414/sd-image-sorter)。
