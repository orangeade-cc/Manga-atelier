# Manga Atelier v0.10 原生前端

改界面从 `native-lab/cpu/src/` 开始。这里用 Rust 和 CPUI 0.5 编写。仓库根目录的 ui 是旧版 WebView 界面，可用于对照。

### 在 Windows 预览

安装 Rust MSVC 工具链和 Visual Studio C++ 生成工具。在解压后的项目根目录运行

```powershell
cargo run --manifest-path native-lab/cpu/Cargo.toml --locked --bin atelier-editor
```

调试版会读取本机偏好。试改页面请先复制一份工程，工作台会自动保存。空书架可新建工程，无需联网生图。独立交接包保留了编译所需的共享代码，不含本机偏好、词库和工程。

### 改哪里

| 界面 | cpu/src 内的文件 |
| --- | --- |
| 全局配色、字号、行高、圆角 | appearance.rs 的 palette |
| 主窗口、画布事件、快捷键、选中对象 | editor.rs |
| 首页、看图、总览 | shelf.rs、reader_view.rs、overview.rs |
| 画布底栏、页面与版本窗口 | workbench.rs |
| 分镜生图、词条、角色 | controls.rs、tags.rs |
| 画师串与模板 | artist_ui.rs、library.rs |
| 气泡、字体和浮动工具 | typeset.rs、fonts.rs、float_bar.rs |
| 图层、候选与图片 | dock.rs、gallery.rs |
| 设置、队列、批量生成 | preferences_ui.rs、queue_ui.rs、batch.rs |
| 右键与命令 | context.rs、commands.rs |

先在 appearance.rs 调整控件尺寸，再检查 editor.rs 和各面板里的固定宽高。用 1020×670 和最大化窗口各看一次，检查中文输入、滚动、浮层遮挡和缩放后的点击位置。

### 交回改动

只改外观时，保留 studio.rs 的队列和偏好处理、spec.rs 的请求组装，以及 native-lab/src 的画布与文档逻辑。工程存储和网络接口在 crates。交回改过的 cpu/src 文件或补丁即可。完整仓库有本地样稿时可运行 native-lab/test-editor.ps1 做交互回归。
