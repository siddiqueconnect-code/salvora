//! Lists the drives a user can recover from: mounted volumes (C:, E: ...) and,
//! for advanced use, whole physical disks (needed when a partition was deleted
//! or the drive was formatted and no longer has a drive letter).

use serde::Serialize;
use sysinfo::Disks;

#[derive(Serialize, Clone, Debug)]
pub struct Source {
    /// Path handed to the PhotoRec engine, e.g. `\\.\E:` or `/dev/sdb1`.
    pub device: String,
    /// Friendly name for the UI.
    pub label: String,
    /// "volume" or "physical".
    pub kind: String,
    pub mount_point: Option<String>,
    pub file_system: Option<String>,
    pub total_bytes: u64,
    pub free_bytes: Option<u64>,
    pub removable: bool,
    /// "ssd", "hdd" or "unknown".
    pub media: String,
}

#[tauri::command]
pub fn list_sources() -> Vec<Source> {
    let mut out = volumes();
    out.extend(physical_disks());
    out
}

fn volumes() -> Vec<Source> {
    let disks = Disks::new_with_refreshed_list();
    let mut out = Vec::new();
    for d in disks.list() {
        let mount = d.mount_point().to_string_lossy().to_string();
        let name = d.name().to_string_lossy().to_string();
        let fs = d.file_system().to_string_lossy().to_string();
        // Skip pseudo file systems on Linux/macOS.
        if cfg!(not(windows))
            && (!name.starts_with("/dev/") || mount.starts_with("/boot") || mount.starts_with("/snap"))
        {
            continue;
        }
        let device = if cfg!(windows) {
            // "E:\" -> "\\.\E:"
            let letter = mount.trim_end_matches('\\').trim_end_matches('/');
            format!(r"\\.\{}", letter)
        } else {
            name.clone()
        };
        let pretty = if cfg!(windows) {
            let letter = mount.trim_end_matches('\\');
            if name.is_empty() { format!("Local Disk ({})", letter) } else { format!("{} ({})", name, letter) }
        } else {
            format!("{} ({})", mount, name)
        };
        let media = match d.kind() {
            sysinfo::DiskKind::SSD => "ssd",
            sysinfo::DiskKind::HDD => "hdd",
            _ => "unknown",
        };
        out.push(Source {
            device,
            label: pretty,
            kind: "volume".into(),
            mount_point: Some(mount),
            file_system: if fs.is_empty() { None } else { Some(fs) },
            total_bytes: d.total_space(),
            free_bytes: Some(d.available_space()),
            removable: d.is_removable(),
            media: media.into(),
        });
    }
    out
}

#[cfg(windows)]
fn physical_disks() -> Vec<Source> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Ioctl::{GET_LENGTH_INFORMATION, IOCTL_DISK_GET_LENGTH_INFO};
    use windows_sys::Win32::System::IO::DeviceIoControl;

    let mut out = Vec::new();
    for n in 0..32u32 {
        let path = format!(r"\\.\PhysicalDrive{}", n);
        let wide: Vec<u16> = OsStr::new(&path).encode_wide().chain(std::iter::once(0)).collect();
        unsafe {
            let h = CreateFileW(
                wide.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if h == INVALID_HANDLE_VALUE {
                continue;
            }
            let mut info: GET_LENGTH_INFORMATION = std::mem::zeroed();
            let mut returned = 0u32;
            let ok = DeviceIoControl(
                h,
                IOCTL_DISK_GET_LENGTH_INFO,
                std::ptr::null(),
                0,
                &mut info as *mut _ as *mut _,
                std::mem::size_of::<GET_LENGTH_INFORMATION>() as u32,
                &mut returned,
                std::ptr::null_mut(),
            );
            CloseHandle(h);
            let size = if ok != 0 { info.Length as u64 } else { 0 };
            out.push(Source {
                device: path,
                label: format!("Physical Disk {}", n),
                kind: "physical".into(),
                mount_point: None,
                file_system: None,
                total_bytes: size,
                free_bytes: None,
                removable: false,
                media: "unknown".into(),
            });
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn physical_disks() -> Vec<Source> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir("/sys/block") else { return out };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with("loop") || name.starts_with("ram") || name.starts_with("zram") || name.starts_with("dm-") {
            continue;
        }
        let base = e.path();
        let read = |f: &str| std::fs::read_to_string(base.join(f)).unwrap_or_default().trim().to_string();
        let sectors: u64 = read("size").parse().unwrap_or(0);
        let removable = read("removable") == "1";
        let media = match read("queue/rotational").as_str() {
            "0" => "ssd",
            "1" => "hdd",
            _ => "unknown",
        };
        let model = read("device/model");
        out.push(Source {
            device: format!("/dev/{}", name),
            label: if model.is_empty() { format!("Disk /dev/{}", name) } else { format!("{} (/dev/{})", model, name) },
            kind: "physical".into(),
            mount_point: None,
            file_system: None,
            total_bytes: sectors * 512,
            free_bytes: None,
            removable,
            media: media.into(),
        });
    }
    out
}

#[cfg(not(any(windows, target_os = "linux")))]
fn physical_disks() -> Vec<Source> {
    Vec::new()
}

/// The engine cannot read a volume through its drive letter (`\\.\E:`) on
/// Windows, but it reads the physical disk fine. This maps a drive letter to
/// the physical disk and the partition number the volume lives on.
/// Returns (`\\.\PhysicalDriveN`, partition number; 0 = disk has no partition table).
#[cfg(windows)]
pub fn volume_to_physical(device: &str) -> Option<(String, u32)> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::Ioctl::{IOCTL_STORAGE_GET_DEVICE_NUMBER, STORAGE_DEVICE_NUMBER};
    use windows_sys::Win32::System::IO::DeviceIoControl;

    let rest = device.strip_prefix(r"\\.\")?;
    if rest.len() != 2 || !rest.ends_with(':') {
        return None;
    }
    let wide: Vec<u16> = OsStr::new(device).encode_wide().chain(std::iter::once(0)).collect();
    unsafe {
        let h = CreateFileW(
            wide.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut num: STORAGE_DEVICE_NUMBER = std::mem::zeroed();
        let mut returned = 0u32;
        let ok = DeviceIoControl(
            h,
            IOCTL_STORAGE_GET_DEVICE_NUMBER,
            std::ptr::null(),
            0,
            &mut num as *mut _ as *mut _,
            std::mem::size_of::<STORAGE_DEVICE_NUMBER>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        );
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
        Some((format!(r"\\.\PhysicalDrive{}", num.DeviceNumber), num.PartitionNumber))
    }
}

#[cfg(not(windows))]
pub fn volume_to_physical(_device: &str) -> Option<(String, u32)> {
    None
}
