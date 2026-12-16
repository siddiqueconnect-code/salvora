//! File Integrity Monitoring (FIM).
//!
//! A *baseline* is a snapshot of every file under the chosen folders: its
//! SHA-256 hash, size and modified time. Later, a *scan* compares the disk
//! against the baseline and reports files that were added, removed or
//! modified. *Watch* mode keeps a live file-system watcher running and raises an
//! alert the moment a monitored file changes.

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

#[derive(Default)]
pub struct FimState {
    store_dir: Mutex<Option<PathBuf>>,
    watchers: Mutex<HashMap<String, RecommendedWatcher>>,
}

impl FimState {
    pub fn set_store_dir(&self, dir: PathBuf) {
        let _ = std::fs::create_dir_all(&dir);
        *self.store_dir.lock().unwrap() = Some(dir);
    }
    fn dir(&self) -> Result<PathBuf, String> {
        self.store_dir.lock().unwrap().clone().ok_or_else(|| "FIM storage not ready".to_string())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FileRecord {
    pub sha256: String,
    pub size: u64,
    pub modified: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Baseline {
    pub id: String,
    pub name: String,
    pub paths: Vec<String>,
    pub exclude: Vec<String>,
    pub created: String,
    pub updated: String,
    pub files: BTreeMap<String, FileRecord>,
}

#[derive(Serialize, Clone, Debug)]
pub struct BaselineSummary {
    pub id: String,
    pub name: String,
    pub paths: Vec<String>,
    pub created: String,
    pub updated: String,
    pub file_count: usize,
    pub watching: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Change {
    pub path: String,
    /// "added", "removed" or "modified"
    pub kind: String,
    pub old_sha256: Option<String>,
    pub new_sha256: Option<String>,
    pub old_size: Option<u64>,
    pub new_size: Option<u64>,
}

#[derive(Serialize, Clone, Debug)]
pub struct ScanReport {
    pub baseline_id: String,
    pub scanned_at: String,
    pub files_checked: usize,
    pub added: usize,
    pub removed: usize,
    pub modified: usize,
    pub changes: Vec<Change>,
}

#[derive(Serialize, Clone)]
struct HashProgress {
    baseline_id: String,
    done: usize,
    current: String,
}

#[derive(Serialize, Clone)]
pub struct Alert {
    pub baseline_id: String,
    pub baseline_name: String,
    pub time: String,
    pub change: Change,
}

// ---------- hashing helpers ----------

pub fn hash_file(path: &Path) -> std::io::Result<FileRecord> {
    let mut f = std::fs::File::open(path)?;
    let md = f.metadata()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let modified = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Ok(FileRecord { sha256: hex::encode(hasher.finalize()), size: md.len(), modified })
}

fn is_excluded(path: &Path, exclude: &[String]) -> bool {
    let p = path.to_string_lossy().to_lowercase();
    exclude.iter().any(|e| !e.is_empty() && p.contains(&e.to_lowercase()))
}

/// Walks the roots and hashes every regular file.
pub fn snapshot(
    roots: &[String],
    exclude: &[String],
    mut on_file: impl FnMut(usize, &str),
) -> BTreeMap<String, FileRecord> {
    let mut files = BTreeMap::new();
    for root in roots {
        for entry in walkdir::WalkDir::new(root).follow_links(false).into_iter().flatten() {
            if !entry.file_type().is_file() || is_excluded(entry.path(), exclude) {
                continue;
            }
            let key = entry.path().to_string_lossy().to_string();
            if let Ok(rec) = hash_file(entry.path()) {
                files.insert(key.clone(), rec);
                on_file(files.len(), &key);
            }
        }
    }
    files
}

/// Compares two snapshots.
pub fn diff(old: &BTreeMap<String, FileRecord>, new: &BTreeMap<String, FileRecord>) -> Vec<Change> {
    let mut changes = Vec::new();
    for (path, o) in old {
        match new.get(path) {
            None => changes.push(Change {
                path: path.clone(),
                kind: "removed".into(),
                old_sha256: Some(o.sha256.clone()),
                new_sha256: None,
                old_size: Some(o.size),
                new_size: None,
            }),
            Some(n) if n.sha256 != o.sha256 => changes.push(Change {
                path: path.clone(),
                kind: "modified".into(),
                old_sha256: Some(o.sha256.clone()),
                new_sha256: Some(n.sha256.clone()),
                old_size: Some(o.size),
                new_size: Some(n.size),
            }),
            _ => {}
        }
    }
    for (path, n) in new {
        if !old.contains_key(path) {
            changes.push(Change {
                path: path.clone(),
                kind: "added".into(),
                old_sha256: None,
                new_sha256: Some(n.sha256.clone()),
                old_size: None,
                new_size: Some(n.size),
            });
        }
    }
    changes
}

// ---------- storage ----------

fn baseline_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

fn load(dir: &Path, id: &str) -> Result<Baseline, String> {
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("Invalid baseline id".into());
    }
    let text = std::fs::read_to_string(baseline_path(dir, id)).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

fn save(dir: &Path, b: &Baseline) -> Result<(), String> {
    let text = serde_json::to_string(b).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{}.json.tmp", b.id));
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, baseline_path(dir, &b.id)).map_err(|e| e.to_string())
}

fn now() -> String {
    chrono::Local::now().to_rfc3339()
}

// ---------- commands ----------

#[tauri::command]
pub fn fim_list(state: State<FimState>) -> Result<Vec<BaselineSummary>, String> {
    let dir = state.dir()?;
    let watching = state.watchers.lock().unwrap();
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        if p.extension().map(|x| x == "json").unwrap_or(false) {
            if let Ok(text) = std::fs::read_to_string(&p) {
                if let Ok(b) = serde_json::from_str::<Baseline>(&text) {
                    out.push(BaselineSummary {
                        watching: watching.contains_key(&b.id),
                        id: b.id,
                        name: b.name,
                        paths: b.paths,
                        created: b.created,
                        updated: b.updated,
                        file_count: b.files.len(),
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| b.created.cmp(&a.created));
    Ok(out)
}

#[tauri::command]
pub async fn fim_create_baseline(
    app: AppHandle,
    state: State<'_, FimState>,
    name: String,
    paths: Vec<String>,
    exclude: Vec<String>,
) -> Result<BaselineSummary, String> {
    if paths.is_empty() {
        return Err("Choose at least one folder to monitor.".into());
    }
    let dir = state.dir()?;
    let id = uuid::Uuid::new_v4().to_string();
    let id2 = id.clone();
    let roots = paths.clone();
    let excl = exclude.clone();
    let app2 = app.clone();
    let files = tauri::async_runtime::spawn_blocking(move || {
        snapshot(&roots, &excl, |done, current| {
            if done % 25 == 0 {
                let _ = app2.emit(
                    "fim-hash-progress",
                    HashProgress { baseline_id: id2.clone(), done, current: current.to_string() },
                );
            }
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    let t = now();
    let b = Baseline {
        id: id.clone(),
        name: if name.trim().is_empty() { "Untitled baseline".into() } else { name },
        paths,
        exclude,
        created: t.clone(),
        updated: t,
        files,
    };
    save(&dir, &b)?;
    Ok(BaselineSummary {
        id: b.id,
        name: b.name,
        paths: b.paths,
        created: b.created,
        updated: b.updated,
        file_count: b.files.len(),
        watching: false,
    })
}

#[tauri::command]
pub fn fim_delete(state: State<FimState>, id: String) -> Result<(), String> {
    let dir = state.dir()?;
    state.watchers.lock().unwrap().remove(&id);
    load(&dir, &id)?; // validates id
    std::fs::remove_file(baseline_path(&dir, &id)).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fim_scan(app: AppHandle, state: State<'_, FimState>, id: String) -> Result<ScanReport, String> {
    let dir = state.dir()?;
    let b = load(&dir, &id)?;
    let app2 = app.clone();
    let id2 = id.clone();
    let report = tauri::async_runtime::spawn_blocking(move || {
        let current = snapshot(&b.paths, &b.exclude, |done, cur| {
            if done % 25 == 0 {
                let _ = app2.emit(
                    "fim-hash-progress",
                    HashProgress { baseline_id: id2.clone(), done, current: cur.to_string() },
                );
            }
        });
        let changes = diff(&b.files, &current);
        ScanReport {
            baseline_id: b.id.clone(),
            scanned_at: now(),
            files_checked: current.len(),
            added: changes.iter().filter(|c| c.kind == "added").count(),
            removed: changes.iter().filter(|c| c.kind == "removed").count(),
            modified: changes.iter().filter(|c| c.kind == "modified").count(),
            changes,
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(report)
}

/// Re-hashes everything and makes the current state the new trusted baseline.
#[tauri::command]
pub async fn fim_accept_changes(state: State<'_, FimState>, id: String) -> Result<(), String> {
    let dir = state.dir()?;
    let mut b = load(&dir, &id)?;
    let roots = b.paths.clone();
    let excl = b.exclude.clone();
    let files = tauri::async_runtime::spawn_blocking(move || snapshot(&roots, &excl, |_, _| {}))
        .await
        .map_err(|e| e.to_string())?;
    b.files = files;
    b.updated = now();
    save(&dir, &b)
}

#[tauri::command]
pub fn fim_watch_start(app: AppHandle, state: State<FimState>, id: String) -> Result<(), String> {
    let dir = state.dir()?;
    let b = load(&dir, &id)?;
    let baseline_files = Mutex::new(b.files.clone());
    let exclude = b.exclude.clone();
    let bid = b.id.clone();
    let bname = b.name.clone();

    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(event) = res else { return };
        for path in event.paths {
            if is_excluded(&path, &exclude) || path.is_dir() {
                continue;
            }
            let key = path.to_string_lossy().to_string();
            let known = baseline_files.lock().unwrap().get(&key).cloned();
            let current = if path.is_file() { hash_file(&path).ok() } else { None };
            let change = match (&known, &current) {
                (Some(o), Some(n)) if o.sha256 != n.sha256 => Some(("modified", known.clone(), current.clone())),
                (Some(_), None) => Some(("removed", known.clone(), None)),
                (None, Some(_)) => Some(("added", None, current.clone())),
                _ => None,
            };
            if let Some((kind, o, n)) = change {
                let alert = Alert {
                    baseline_id: bid.clone(),
                    baseline_name: bname.clone(),
                    time: now(),
                    change: Change {
                        path: key.clone(),
                        kind: kind.into(),
                        old_sha256: o.as_ref().map(|r| r.sha256.clone()),
                        new_sha256: n.as_ref().map(|r| r.sha256.clone()),
                        old_size: o.as_ref().map(|r| r.size),
                        new_size: n.as_ref().map(|r| r.size),
                    },
                };
                let _ = app.emit("fim-alert", alert);
            }
        }
    })
    .map_err(|e| e.to_string())?;

    for p in &b.paths {
        watcher
            .watch(Path::new(p), RecursiveMode::Recursive)
            .map_err(|e| format!("Cannot watch {p}: {e}"))?;
    }
    state.watchers.lock().unwrap().insert(id, watcher);
    Ok(())
}

#[tauri::command]
pub fn fim_watch_stop(state: State<FimState>, id: String) -> Result<(), String> {
    state.watchers.lock().unwrap().remove(&id);
    Ok(())
}

/// Writes a CSV report the user can open in Excel.
#[tauri::command]
pub fn fim_export_report(path: String, changes: Vec<serde_json::Value>) -> Result<(), String> {
    fn esc(s: &str) -> String {
        format!("\"{}\"", s.replace('"', "\"\""))
    }
    let mut out = String::from("change,path,old_sha256,new_sha256,old_size,new_size,time\n");
    for c in changes {
        let g = |k: &str| c.get(k).map(|v| v.as_str().map(String::from).unwrap_or_else(|| if v.is_null() { String::new() } else { v.to_string() })).unwrap_or_default();
        out.push_str(&[g("kind"), esc(&g("path")), g("old_sha256"), g("new_sha256"), g("old_size"), g("new_size"), g("time")].join(","));
        out.push('\n');
    }
    std::fs::write(path, out).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_added_removed_modified() {
        let tmp = std::env::temp_dir().join(format!("salvora-fim-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("a.txt"), "one").unwrap();
        std::fs::write(tmp.join("b.txt"), "two").unwrap();
        let roots = vec![tmp.to_string_lossy().to_string()];
        let base = snapshot(&roots, &[], |_, _| {});
        assert_eq!(base.len(), 2);

        std::fs::write(tmp.join("a.txt"), "changed").unwrap();
        std::fs::remove_file(tmp.join("b.txt")).unwrap();
        std::fs::write(tmp.join("c.txt"), "new").unwrap();
        let now = snapshot(&roots, &[], |_, _| {});
        let mut kinds: Vec<_> = diff(&base, &now).into_iter().map(|c| c.kind).collect();
        kinds.sort();
        assert_eq!(kinds, vec!["added", "modified", "removed"]);
        std::fs::remove_dir_all(tmp).unwrap();
    }

    #[test]
    fn exclusion() {
        assert!(is_excluded(Path::new("C:/data/node_modules/x.js"), &["node_modules".into()]));
        assert!(!is_excluded(Path::new("C:/data/x.js"), &["node_modules".into()]));
    }
}
