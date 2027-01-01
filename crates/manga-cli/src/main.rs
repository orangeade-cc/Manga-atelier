use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use manga_core::{Patch, Project};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

#[derive(Parser)]
#[command(name = "manga", version, about = "Manga Atelier 离线工程工具")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 读取最近操作的原生编辑窗口，包含未保存的当前页
    Context {
        #[arg(long)]
        session: Option<String>,
        #[arg(long)]
        candidates: bool,
    },
    /// 在新目录创建空白工程
    Create {
        dir: PathBuf,
        #[arg(long)]
        title: String,
    },
    /// 查看当前工程或指定版本
    Inspect {
        dir: PathBuf,
        #[arg(long)]
        revision: Option<i64>,
    },
    /// 校验当前工程的页面、对象和几何
    Validate { dir: PathBuf },
    /// 按版本应用一批修改，--dry-run 只读预检
    Apply {
        dir: PathBuf,
        #[arg(long)]
        patch: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    /// 将指定页或格提交到工作台，默认拉起未打开的桌面端
    Generate {
        dir: PathBuf,
        #[arg(long, required = true, value_delimiter = ',')]
        pages: Vec<String>,
        #[arg(long, value_delimiter = ',')]
        panels: Vec<String>,
        #[arg(long)]
        missing: bool,
        #[arg(long)]
        queue_only: bool,
    },
    /// 当前版本精简另存为独立工程
    Archive {
        dir: PathBuf,
        #[arg(long)]
        dest: PathBuf,
        #[arg(long)]
        notes: bool,
    },
    /// 列出已保存的工程版本
    History { dir: PathBuf },
}

fn run() -> Result<Value> {
    Ok(match Cli::parse().command {
        Command::Context {
            session,
            candidates,
        } => manga_core::live::context(session.as_deref(), candidates)?,
        Command::Create { dir, title } => json!(Project::create(&dir, title)?.snapshot(None)?),
        Command::Inspect { dir, revision } => {
            json!(Project::open(&dir, false)?.snapshot(revision)?)
        }
        Command::Generate {
            dir,
            pages,
            panels,
            missing,
            queue_only,
        } => {
            let requests = Project::open(&dir, true)?.enqueue(&pages, &panels, missing)?;
            let mut launched = false;
            if !queue_only && !requests.is_empty() {
                let file = fs::File::options()
                    .create(true)
                    .truncate(false)
                    .write(true)
                    .open(dir.join(".desktop.lock"))?;
                match file.try_lock() {
                    Ok(()) => {
                        let binary = std::env::current_exe()?;
                        let native = binary.with_file_name(format!(
                            "atelier-editor{}",
                            std::env::consts::EXE_SUFFIX
                        ));
                        let exe = if native.is_file() {
                            native
                        } else {
                            binary.with_file_name(format!(
                                "manga-atelier{}",
                                std::env::consts::EXE_SUFFIX
                            ))
                        };
                        let mut cmd = std::process::Command::new(exe);
                        cmd.arg(dir.canonicalize()?)
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn()
                            .context("已入队，未能打开工作台，请手动打开工程")?;
                        launched = true;
                    }
                    Err(std::fs::TryLockError::WouldBlock) => (),
                    Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
                }
            }
            json!({"queued":requests,"launched":launched})
        }
        Command::Archive { dir, dest, notes } => {
            let revision = Project::open(&dir, false)?.current_revision()?;
            json!(manga_core::archive(&dir, &dest, revision, notes)?)
        }
        Command::History { dir } => json!(Project::open(&dir, false)?.history()?),
        Command::Validate { dir } => {
            let state = Project::open(&dir, false)?.snapshot(None)?;
            json!({"valid":true,"revision":state.revision,"page_count":state.book.pages.len()})
        }
        Command::Apply {
            dir,
            patch,
            dry_run,
        } => {
            let text = if patch.as_os_str() == "-" {
                std::io::read_to_string(std::io::stdin().lock())?
            } else {
                fs::read_to_string(&patch)
                    .with_context(|| format!("读取失败 {}", patch.display()))?
            };
            let patch: Patch = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
            json!(Project::open(&dir, !dry_run)?.apply(patch, dry_run)?)
        }
    })
}
fn main() {
    match run() {
        Ok(value) => println!("{value}"),
        Err(e) => {
            eprintln!("{}", json!({"error":format!("{e:#}")}));
            std::process::exit(1);
        }
    }
}
