//! Read-only access to an editor snapshot. Only the socket and a timestamp live on disk.
use crate::Page;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
#[cfg(windows)]
use uds_windows::{UnixListener, UnixStream};

#[derive(Clone)]
pub struct ContextPage {
    pub revision: i64,
    pub generation: u64,
    pub dirty: bool,
    pub number: usize,
    pub count: usize,
    pub page: Page,
    pub selected: Option<String>,
    pub overview: bool,
    pub zoom: f32,
}
fn root() -> PathBuf {
    std::env::var_os("MANGA_SESSION_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
                .expect("user directory")
                .join(".atelier-live")
        })
}
pub struct Live {
    dir: tempfile::TempDir,
    latest: Arc<Mutex<Option<ContextPage>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Live {
    pub fn start(project: &Path) -> Result<Self> {
        Self::at(&root(), project)
    }
    fn at(parent: &Path, project: &Path) -> Result<Self> {
        fs::create_dir_all(parent)?;
        let dir = tempfile::Builder::new()
            .prefix("ma-")
            .rand_bytes(12)
            .tempdir_in(parent)?;
        let listener = UnixListener::bind(dir.path().join("ctx"))?;
        let id = dir
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let project = project.canonicalize()?;
        let latest = Arc::new(Mutex::new(None::<ContextPage>));
        let shared = latest.clone();
        let thread = std::thread::spawn(move || {
            while let Ok((mut stream, _)) = listener.accept() {
                let Some(data) = shared.lock().unwrap().clone() else {
                    break;
                };
                let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut request = [0u8; 1];
                if stream.read_exact(&mut request).is_err() {
                    continue;
                }
                let mut page = data.page;
                if request[0] != 1 {
                    for p in page.panels.iter_mut().chain(page.full.iter_mut()) {
                        p.candidates.clear()
                    }
                }
                let response = json!({"session":id,"project":project,"revision":data.revision,
                    "generation":data.generation,"dirty":data.dirty,"page_number":data.number,"page_count":data.count,
                    "selected_id":data.selected,"overview":data.overview,"zoom":data.zoom,"page":page});
                let _ = stream.write_all(response.to_string().as_bytes());
            }
        });
        Ok(Self {
            dir,
            latest,
            thread: Some(thread),
        })
    }
    pub fn publish(&self, snapshot: ContextPage) {
        *self.latest.lock().unwrap() = Some(snapshot);
    }
    pub fn activate(&self) -> Result<()> {
        fs::write(self.dir.path().join("focus"), [])?;
        Ok(())
    }
}
impl Drop for Live {
    fn drop(&mut self) {
        *self.latest.lock().unwrap() = None;
        if let Ok(_wake) = UnixStream::connect(self.dir.path().join("ctx"))
            && let Some(thread) = self.thread.take()
        {
            let _ = thread.join();
        }
    }
}
pub fn context(session: Option<&str>, candidates: bool) -> Result<Value> {
    read(&root(), session, candidates)
}
fn read(parent: &Path, session: Option<&str>, candidates: bool) -> Result<Value> {
    let mut windows = vec![];
    for entry in fs::read_dir(parent)
        .context("没有已打开的原生编辑会话")?
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("ma-") || session.is_some_and(|s| s != name) {
            continue;
        }
        if let Ok(time) = fs::metadata(entry.path().join("focus")).and_then(|m| m.modified()) {
            windows.push((time, entry.path()))
        }
    }
    windows.sort_by_key(|v| std::cmp::Reverse(v.0));
    for (_, dir) in windows {
        let Ok(mut socket) = UnixStream::connect(dir.join("ctx")) else {
            continue;
        };
        socket.set_read_timeout(Some(Duration::from_secs(3)))?;
        socket.write_all(&[u8::from(candidates)])?;
        let data: Value = serde_json::from_reader(socket)?;
        ensure!(
            data["session"].as_str() == dir.file_name().and_then(|n| n.to_str()),
            "会话不匹配"
        );
        return Ok(data);
    }
    anyhow::bail!("没有匹配的原生编辑会话")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_context_tracks_focus_and_removes_closed_session() {
        let root = tempfile::tempdir().unwrap();
        let open = |n| {
            let live = Live::at(root.path(), root.path()).unwrap();
            live.publish(ContextPage{revision:3,generation:1,dirty:true,number:n,count:2,selected:Some("b".into()),overview:false,zoom:1.,
                page:serde_json::from_value(json!({"id":"p","title":"test","width":832,"height":1216,"panels":[{"id":"f","rect":[0,0,1,1],"image":"a.png","prompt":"","candidates":[{"image":"b.png"}]}],"bubbles":[]})).unwrap()});
            live.activate().unwrap();
            live
        };
        let first = open(1);
        let get = |s: Option<&str>, all| read(root.path(), s, all).unwrap();
        let a = get(None, false);
        assert!(a["page"]["panels"][0]["candidates"].is_null());
        std::thread::sleep(Duration::from_millis(25));
        let second = open(2);
        assert_eq!(get(None, false)["page_number"], 2);
        let pinned = get(a["session"].as_str(), true);
        assert_eq!(pinned["page_number"], 1);
        assert_eq!(
            pinned["page"]["panels"][0]["candidates"][0]["image"],
            "b.png"
        );
        drop(second);
        assert_eq!(get(None, false)["page_number"], 1);
        drop(first);
        assert!(read(root.path(), None, false).is_err());
    }
}
