//! Runs the PhotoRec engine in its non-interactive `/cmd` mode and reports
//! progress to the UI.
//!
//! Progress comes from two places:
//!  * the engine's JSON log (`/logjson`, PhotoRec 7.3+) which gives sector
//!    position, files found and time estimates;
//!  * the output folder itself, which we scan every second to count recovered
//!    files by type. This works with every engine version.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct RecoveryState {
    job: Mutex<Option<Arc<Job>>>,
}

struct Job {
    child: Mutex<Option<Child>>,
    progress: Mutex<Progress>,
    stop_requested: Mutex<bool>,
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct Progress {
    pub running: bool,
    pub finished: bool,
    pub stopped: bool,
    pub error: Option<String>,
    pub device: String,
    pub dest: String,
    pub elapsed_secs: u64,
    pub pass: Option<u32>,
    pub percent: Option<f64>,
    pub estimated_time: Option<String>,
    pub files_found: u64,
    pub bytes_recovered: u64,
    pub by_type: BTreeMap<String, u64>,
    pub recent: Vec<String>,
}

#[derive(Deserialize, Debug)]
pub struct RecoveryRequest {
    /// Device or disk image path, e.g. `\\.\E:`.
    pub device: String,
    /// Folder where recovered files go. Must be on a different drive.
    pub dest: String,
    /// PhotoRec file-type keys (jpg, mov, doc ...). Empty = everything.
    pub file_types: Vec<String>,
    /// true = only unallocated (free) space; false = whole partition.
    pub free_space_only: bool,
    pub keep_corrupted: bool,
    pub deep_scan: bool,
    /// Optional partition number on a physical disk.
    pub partition: Option<u32>,
    /// File system of the chosen volume, if known (NTFS, FAT32, exFAT ...).
    #[serde(default)]
    pub file_system: Option<String>,
}

#[derive(Serialize)]
pub struct EngineStatus {
    pub found: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub json_progress: bool,
}

fn engine_exe_name() -> &'static str {
    if cfg!(windows) { "salvora-engine.exe" } else { "photorec" }
}

/// Look for the engine next to the app (bundled resource), then on PATH.
fn find_engine(app: &AppHandle) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(res) = app.path().resource_dir() {
        candidates.push(res.join("engine").join(engine_exe_name()));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("engine").join(engine_exe_name()));
        }
    }
    // Development: repo/engine
    candidates.push(PathBuf::from("../engine").join(engine_exe_name()));
    candidates.push(PathBuf::from("engine").join(engine_exe_name()));
    if let Some(found) = candidates.into_iter().find(|p| p.is_file()) {
        return Some(found);
    }
    // System install (Linux: apt install testdisk)
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|d| d.join(engine_exe_name()))
        .find(|p| p.is_file())
}

fn hidden_command(exe: &Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
        // The engine's console UI needs a terminal type; its terminfo files
        // ship next to it in the engine folder.
        cmd.env("TERM", "cygwin");
        if let Some(dir) = exe.parent() {
            cmd.env("TERMINFO_DIRS", dir);
        }
    }
    cmd
}

fn engine_version(exe: &Path) -> Option<String> {
    let out = hidden_command(exe).arg("/version").stdin(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    text.lines()
        .find(|l| l.contains("PhotoRec") || l.to_lowercase().contains("version"))
        .map(|l| l.trim().to_string())
}

/// PhotoRec 7.3 added `/logjson` with machine-readable progress.
fn supports_json(version: &Option<String>) -> bool {
    let Some(v) = version else { return false };
    let digits: String = v
        .split_whitespace()
        .find(|w| w.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false))
        .unwrap_or("")
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let mut parts = digits.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    (major, minor) >= (7, 3)
}

#[tauri::command]
pub fn engine_status(app: AppHandle) -> EngineStatus {
    match find_engine(&app) {
        Some(p) => {
            let version = engine_version(&p);
            EngineStatus {
                found: true,
                json_progress: supports_json(&version),
                path: Some(p.to_string_lossy().to_string()),
                version,
            }
        }
        None => EngineStatus { found: false, path: None, version: None, json_progress: false },
    }
}

/// Builds the PhotoRec `/cmd` script, e.g.
/// `options,keep_corrupted_file_no,fileopt,everything,disable,jpg,enable,freespace,search`
pub fn build_cmd_script(req: &RecoveryRequest) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(n) = req.partition {
        parts.push(n.to_string());
    }
    parts.push("options".into());
    parts.push(if req.keep_corrupted { "keep_corrupted_file" } else { "keep_corrupted_file_no" }.into());
    if req.deep_scan {
        parts.push("paranoid_bf".into());
        parts.push("expert".into());
    } else {
        parts.push("paranoid".into());
    }
    parts.push("fileopt".into());
    let types: Vec<String> = req
        .file_types
        .iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .collect();
    if types.is_empty() {
        parts.push("everything,enable".into());
    } else {
        parts.push("everything,disable".into());
        for t in types {
            parts.push(format!("{},enable", t));
        }
    }
    parts.push(if req.free_space_only { "freespace" } else { "wholespace" }.into());
    parts.push("search".into());
    parts.join(",")
}

fn same_drive(device: &str, dest: &str) -> bool {
    if cfg!(windows) {
        // device "\\.\E:" vs dest "E:\Recovered"
        let dev_letter = device.trim_start_matches(r"\\.\").chars().next();
        let dest_letter = dest.chars().next();
        matches!((dev_letter, dest_letter), (Some(a), Some(b)) if a.eq_ignore_ascii_case(&b) && device.ends_with(':'))
    } else {
        false
    }
}

#[tauri::command]
pub fn start_recovery(app: AppHandle, state: State<RecoveryState>, mut req: RecoveryRequest) -> Result<(), String> {
    {
        let guard = state.job.lock().unwrap();
        if let Some(job) = guard.as_ref() {
            if job.progress.lock().unwrap().running {
                return Err("A recovery is already running.".into());
            }
        }
    }
    if req.dest.trim().is_empty() {
        return Err("Please choose a folder to save recovered files.".into());
    }
    if same_drive(&req.device, &req.dest) {
        return Err("Save the recovered files to a different drive. Writing to the same drive can overwrite the files you are trying to recover.".into());
    }
    // The engine's free-space mode misses deleted files on FAT32/exFAT (most
    // USB drives and memory cards), so only NTFS uses it.
    let is_ntfs = req.file_system.as_deref().map(|f| f.eq_ignore_ascii_case("ntfs")).unwrap_or(false);
    if req.free_space_only && !is_ntfs {
        req.free_space_only = false;
    }
    // Drive letters are scanned through their physical disk + partition.
    let shown_device = req.device.clone();
    if let Some((disk, part)) = crate::disks::volume_to_physical(&req.device) {
        req.device = disk;
        if part > 0 {
            req.partition = Some(part);
        }
    }
    let engine = find_engine(&app).ok_or("Recovery engine not found. Please reinstall Salvora.")?;
    let json_ok = supports_json(&engine_version(&engine));

    let dest = PathBuf::from(&req.dest);
    std::fs::create_dir_all(&dest).map_err(|e| format!("Cannot create destination folder: {e}"))?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let session_dir = dest.join(format!("Salvora-{stamp}"));
    std::fs::create_dir_all(&session_dir).map_err(|e| e.to_string())?;
    let log_path = session_dir.join("engine.log");
    let json_path = session_dir.join("progress.jsonl");

    let mut cmd = hidden_command(&engine);
    cmd.current_dir(&session_dir)
        .arg("/log")
        .arg("/logname")
        .arg(&log_path);
    if json_ok {
        cmd.arg("/logjson").arg(&json_path);
    }
    cmd.arg("/d")
        .arg(session_dir.join("recup_dir"))
        .arg("/cmd")
        .arg(&req.device)
        .arg(build_cmd_script(&req))
        .stdin(Stdio::null());
    // Keep the engine's own console output: it explains failures such as
    // "Unable to open file or device".
    match std::fs::File::create(session_dir.join("engine-output.txt")) {
        Ok(f) => {
            let f2 = f.try_clone().map_err(|e| e.to_string())?;
            cmd.stdout(Stdio::from(f)).stderr(Stdio::from(f2));
        }
        Err(_) => {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        }
    }

    let child = cmd.spawn().map_err(|e| format!("Could not start the recovery engine: {e}"))?;

    let job = Arc::new(Job {
        child: Mutex::new(Some(child)),
        stop_requested: Mutex::new(false),
        progress: Mutex::new(Progress {
            running: true,
            device: shown_device,
            dest: session_dir.to_string_lossy().to_string(),
            ..Default::default()
        }),
    });
    *state.job.lock().unwrap() = Some(job.clone());

    std::thread::spawn(move || monitor(app, job, session_dir, json_path));
    Ok(())
}

fn monitor(app: AppHandle, job: Arc<Job>, session_dir: PathBuf, json_path: PathBuf) {
    let started = Instant::now();
    let mut json_pos: u64 = 0;
    loop {
        std::thread::sleep(Duration::from_millis(1000));

        // 1. Did the engine exit?
        let exit = {
            let mut c = job.child.lock().unwrap();
            match c.as_mut() {
                Some(ch) => ch.try_wait().ok().flatten(),
                None => None,
            }
        };

        // 2. Folder scan: count recovered files by type.
        let (count, bytes, by_type, recent) = scan_output(&session_dir);

        // 3. JSON progress (PhotoRec 7.3+).
        let json = read_json_progress(&json_path, &mut json_pos);

        {
            let mut p = job.progress.lock().unwrap();
            p.elapsed_secs = started.elapsed().as_secs();
            p.files_found = count;
            p.bytes_recovered = bytes;
            p.by_type = by_type;
            p.recent = recent;
            if let Some(j) = json {
                if let Some(pass) = j.get("pass").and_then(|v| v.as_u64()) {
                    p.pass = Some(pass as u32);
                }
                let cur = j.get("current_sector").and_then(|v| v.as_f64());
                let tot = j.get("total_sectors").and_then(|v| v.as_f64());
                if let (Some(c), Some(t)) = (cur, tot) {
                    if t > 0.0 {
                        p.percent = Some((c / t * 100.0).clamp(0.0, 100.0));
                    }
                }
                if let Some(e) = j.get("estimated_time").and_then(|v| v.as_str()) {
                    p.estimated_time = Some(e.to_string());
                }
            }
            if let Some(status) = exit {
                p.running = false;
                p.finished = true;
                p.stopped = *job.stop_requested.lock().unwrap();
                if !p.stopped && p.files_found == 0 {
                    let out = std::fs::read_to_string(session_dir.join("engine-output.txt")).unwrap_or_default();
                    let reason = out
                        .lines()
                        .map(|l| l.trim())
                        .find(|l| l.starts_with("Unable") || l.contains("rror"))
                        .unwrap_or("")
                        .to_string();
                    p.error = Some(if !status.success() {
                        format!(
                            "The recovery engine could not read the drive (code {:?}). {} Make sure Salvora runs as Administrator and the drive is connected. Logs: {}",
                            status.code(), reason, session_dir.display()
                        )
                    } else {
                        "No files were found. Try again with \"Full: whole drive\" and \"Deep scan\", or choose the whole physical disk (turn on Show physical disks).".to_string()
                    });
                }
                if !p.stopped {
                    p.percent = Some(100.0);
                }
            }
            let _ = app.emit("recovery-progress", p.clone());
        }
        if exit.is_some() {
            break;
        }
    }
}

/// Returns the newest `progress` record appended to the JSON log since `pos`.
fn read_json_progress(path: &Path, pos: &mut u64) -> Option<serde_json::Value> {
    let mut f = std::fs::File::open(path).ok()?;
    f.seek(SeekFrom::Start(*pos)).ok()?;
    let mut reader = BufReader::new(f);
    let mut last = None;
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).ok()?;
        if n == 0 || !line.ends_with('\n') {
            break; // EOF or partial line still being written
        }
        *pos += n as u64;
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim()) {
            if v.get("type").and_then(|t| t.as_str()) == Some("progress") {
                last = Some(v);
            }
        }
    }
    last
}

fn scan_output(session_dir: &Path) -> (u64, u64, BTreeMap<String, u64>, Vec<String>) {
    let mut count = 0;
    let mut bytes = 0;
    let mut by_type: BTreeMap<String, u64> = BTreeMap::new();
    let mut newest: Vec<(std::time::SystemTime, String)> = Vec::new();
    for entry in walkdir::WalkDir::new(session_dir).min_depth(2).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "report.xml" {
            continue;
        }
        let ext = Path::new(&name)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_else(|| "other".into());
        count += 1;
        *by_type.entry(ext).or_default() += 1;
        if let Ok(md) = entry.metadata() {
            bytes += md.len();
            if let Ok(m) = md.modified() {
                newest.push((m, name));
            }
        }
    }
    newest.sort_by(|a, b| b.0.cmp(&a.0));
    let recent = newest.into_iter().take(12).map(|(_, n)| n).collect();
    (count, bytes, by_type, recent)
}

#[tauri::command]
pub fn stop_recovery(state: State<RecoveryState>) -> Result<(), String> {
    let guard = state.job.lock().unwrap();
    let Some(job) = guard.as_ref() else { return Ok(()) };
    *job.stop_requested.lock().unwrap() = true;
    if let Some(child) = job.child.lock().unwrap().as_mut() {
        let _ = child.kill();
    }
    Ok(())
}

#[tauri::command]
pub fn recovery_status(state: State<RecoveryState>) -> Option<Progress> {
    state.job.lock().unwrap().as_ref().map(|j| j.progress.lock().unwrap().clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(types: &[&str], free: bool) -> RecoveryRequest {
        RecoveryRequest {
            device: r"\\.\E:".into(),
            dest: r"D:\out".into(),
            file_types: types.iter().map(|s| s.to_string()).collect(),
            free_space_only: free,
            keep_corrupted: false,
            deep_scan: false,
            partition: None,
            file_system: None,
        }
    }

    #[test]
    fn everything_script() {
        assert_eq!(
            build_cmd_script(&req(&[], true)),
            "options,keep_corrupted_file_no,paranoid,fileopt,everything,enable,freespace,search"
        );
    }

    #[test]
    fn selected_types_script() {
        assert_eq!(
            build_cmd_script(&req(&["jpg", "mov", "bad;rm"], false)),
            "options,keep_corrupted_file_no,paranoid,fileopt,everything,disable,jpg,enable,mov,enable,wholespace,search"
        );
    }

    #[test]
    fn json_version_detection() {
        assert!(supports_json(&Some("PhotoRec 7.3-WIP, Data Recovery Utility".into())));
        assert!(!supports_json(&Some("PhotoRec 7.2, Data Recovery Utility".into())));
        assert!(!supports_json(&None));
    }
}
