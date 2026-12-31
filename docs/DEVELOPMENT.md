# 构建与开发

## 启动桌面版

在仓库根目录使用 PowerShell。开发机使用 Node 26、npm、Rust MSVC、Windows SDK 和 WebView2。仓库的 rust-toolchain.toml 指定构建工具链。Tauri 编译时嵌入前端，每次修改前端后依次重建 UI 和桌面程序。

```powershell
npm --prefix ui ci
npm --prefix ui run build
cargo build --workspace --locked
./target/debug/manga-atelier.exe
```

## 五分钟验证

在仓库根目录用 PowerShell 执行。首次构建需要 Rust、Windows MSVC 工具链及依赖下载。程序使用内置 SQLite，交稿时不需要启动服务。

```powershell
cargo build --locked
$manga = "./target/debug/manga.exe"
$book = Join-Path $PWD ("projects/demo-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path "./projects" -Force | Out-Null
& $manga create $book --title "雪落之前"
& $manga apply $book --patch examples/first.json
& $manga apply $book --patch examples/revise.json --dry-run
& $manga validate $book
& $manga apply $book --patch examples/revise.json
& $manga inspect $book
& $manga history $book
& $manga inspect $book --revision 2
```

第一份交稿得到版本 2、共一页。预检预计两页，实际仍为一页。第二份提交得到版本 3，原来的「月台」移到第二页，只有指定格的正面词改变。旧版仍然可读。重复提交旧补丁应返回冲突。

## 设计与实现

- [工程边界与开发路线](../docs/ARCHITECTURE.md)
- [Agent 交稿协议](../docs/HANDOFF.md) · [首次交稿](../examples/first.json) · [增量返工](../examples/revise.json)
- [功能继承清单](../EDITOR_INHERITANCE.md) · [前端设计任务书](../FRONTEND_BRIEF.md)
- [核心接口](../crates/manga-core/src/lib.rs) · [SQLite 存储](../crates/manga-core/src/storage.rs) · [命令行](../crates/manga-cli/src/main.rs)

## 本地检查

先按上方步骤构建 UI 和 CLI，前端交接测试会在 target 中新建独立验收工程并调用 CLI。

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
npm --prefix ui test
```
