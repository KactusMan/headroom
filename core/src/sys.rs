//! Thin, safe wrappers over the Win32 calls the engine needs.

use std::collections::HashSet;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use windows::Win32::Foundation::{CloseHandle, ERROR_MORE_DATA, ERROR_SUCCESS, NO_ERROR};
use windows::Win32::Storage::FileSystem::{
    GetCompressedFileSizeW, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
    GetVolumeInformationW, GetVolumeNameForVolumeMountPointW,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::*;
use windows::Win32::System::RestartManager::*;
use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, PWSTR};

pub const ATTR_SYSTEM: u32 = 0x4;
pub const ATTR_SPARSE: u32 = 0x200;
pub const ATTR_REPARSE: u32 = 0x400;
pub const ATTR_COMPRESSED: u32 = 0x800;
/// Online-only cloud files (OneDrive and friends): they take no room on this drive.
pub const ATTR_CLOUD_ONLY: u32 = 0x1000 | 0x40000 | 0x400000;

pub fn now() -> i64 {
    unix(SystemTime::now())
}

pub fn unix(t: SystemTime) -> i64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    }
}

/// Converts a Windows FILETIME (100 ns ticks since 1601). Zero means "never set".
pub fn from_filetime(ticks: u64) -> Option<i64> {
    (ticks > 0).then(|| (ticks / 10_000_000) as i64 - 11_644_473_600)
}

pub fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Space the file really takes up, which differs from its length when compressed or sparse.
pub fn size_on_disk(path: &Path, len: u64, attrs: u32) -> u64 {
    if attrs & ATTR_CLOUD_ONLY != 0 {
        return 0;
    }
    if attrs & (ATTR_COMPRESSED | ATTR_SPARSE) == 0 {
        return len;
    }
    let name = wide(path);
    let mut high = 0u32;
    let low = unsafe { GetCompressedFileSizeW(PCWSTR(name.as_ptr()), Some(&mut high)) };
    if low == u32::MAX && std::io::Error::last_os_error().raw_os_error() != Some(0) {
        return len;
    }
    (u64::from(high) << 32) | u64::from(low)
}

#[derive(Clone, Debug, Serialize)]
pub struct Drive {
    pub letter: char,
    pub label: String,
    pub format: String,
    pub total: u64,
    pub free: u64,
    pub system: bool,
}

pub fn drive(letter: char) -> Option<Drive> {
    let root = HSTRING::from(format!(r"{letter}:\"));
    let (mut free, mut total) = (0u64, 0u64);
    let (mut label, mut format) = ([0u16; 261], [0u16; 261]);
    unsafe {
        GetDiskFreeSpaceExW(&root, None, Some(&mut total), Some(&mut free)).ok()?;
        GetVolumeInformationW(&root, Some(&mut label), None, None, None, Some(&mut format)).ok()?;
    }
    let system = std::env::var("SystemDrive")
        .is_ok_and(|d| d.to_uppercase().starts_with(letter.to_ascii_uppercase()));
    Some(Drive {
        letter,
        label: from_wide(&label),
        format: from_wide(&format),
        total,
        free,
        system,
    })
}

/// Built-in and removable drives. Network drives are left out on purpose.
pub fn drives() -> Vec<Drive> {
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    let mut found: Vec<Drive> = (0..26u8)
        .filter(|bit| mask & (1 << bit) != 0)
        .map(|bit| (b'A' + bit) as char)
        .filter(|c| {
            let kind = unsafe { GetDriveTypeW(&HSTRING::from(format!(r"{c}:\"))) };
            kind == FIXED || kind == REMOVABLE
        })
        .filter_map(drive)
        .collect();
    found.sort_by_key(|d| (!d.system, d.letter));
    found
}

pub fn volume_guid(letter: char) -> Option<String> {
    let mut buf = [0u16; 64];
    let root = HSTRING::from(format!(r"{letter}:\"));
    unsafe { GetVolumeNameForVolumeMountPointW(&root, &mut buf).ok()? };
    let name = from_wide(&buf);
    let (start, end) = (name.find('{')?, name.find('}')?);
    Some(name[start..=end].to_string())
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}

/// Opens a file, a `ms-settings:` page or a program through the shell. False if Windows refused.
pub fn shell_open(verb: &str, target: &str, args: &str) -> bool {
    let result = unsafe {
        ShellExecuteW(
            None,
            &HSTRING::from(verb),
            &HSTRING::from(target),
            &HSTRING::from(args),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    result.0 as usize > 32
}

/// Lower-case names of running programs, such as `chrome.exe`.
pub fn running() -> HashSet<String> {
    let mut names = HashSet::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return names;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            names.insert(from_wide(&entry.szExeFile).to_lowercase());
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    names
}

/// Which programs have this file open right now, by their friendly names.
pub fn open_in(path: &Path) -> Vec<String> {
    let name = wide(path);
    let mut session = 0u32;
    let mut key = [0u16; 33];
    unsafe {
        if RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())) != NO_ERROR {
            return Vec::new();
        }
        let mut found = Vec::new();
        if RmRegisterResources(session, Some(&[PCWSTR(name.as_ptr())]), None, None) == NO_ERROR {
            let (mut needed, mut count, mut reasons) = (0u32, 8u32, 0u32);
            let mut list = vec![RM_PROCESS_INFO::default(); 8];
            let mut status = RmGetList(
                session,
                &mut needed,
                &mut count,
                Some(list.as_mut_ptr()),
                &mut reasons,
            );
            if status == ERROR_MORE_DATA {
                count = needed + 4;
                list = vec![RM_PROCESS_INFO::default(); count as usize];
                status = RmGetList(
                    session,
                    &mut needed,
                    &mut count,
                    Some(list.as_mut_ptr()),
                    &mut reasons,
                );
            }
            if status == ERROR_SUCCESS {
                found = list[..count as usize]
                    .iter()
                    .map(|p| from_wide(&p.strAppName))
                    .collect();
                found.dedup();
            }
        }
        let _ = RmEndSession(session);
        found
    }
}

/// A registry key opened for reading only. This program never writes to the registry.
pub struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

impl Key {
    pub fn machine(path: &str) -> Option<Self> {
        Self::open(HKEY_LOCAL_MACHINE, path)
    }

    pub fn user(path: &str) -> Option<Self> {
        Self::open(HKEY_CURRENT_USER, path)
    }

    pub fn sub(&self, path: &str) -> Option<Self> {
        Self::open(self.0, path)
    }

    fn open(parent: HKEY, path: &str) -> Option<Self> {
        let mut key = HKEY::default();
        let status = unsafe {
            RegOpenKeyExW(
                parent,
                &HSTRING::from(path),
                None,
                KEY_READ | KEY_WOW64_64KEY,
                &mut key,
            )
        };
        (status == ERROR_SUCCESS).then_some(Self(key))
    }

    pub fn subkeys(&self) -> Vec<String> {
        let mut names = Vec::new();
        for index in 0.. {
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            let status = unsafe {
                RegEnumKeyExW(
                    self.0,
                    index,
                    Some(PWSTR(buf.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status != ERROR_SUCCESS {
                break;
            }
            names.push(from_wide(&buf));
        }
        names
    }

    pub fn value_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for index in 0.. {
            let mut buf = vec![0u16; 16384];
            let mut len = buf.len() as u32;
            let status = unsafe {
                RegEnumValueW(
                    self.0,
                    index,
                    Some(PWSTR(buf.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status != ERROR_SUCCESS {
                break;
            }
            names.push(from_wide(&buf));
        }
        names
    }

    pub fn bytes(&self, name: &str) -> Option<Vec<u8>> {
        let name = HSTRING::from(name);
        let mut len = 0u32;
        unsafe {
            if RegQueryValueExW(self.0, &name, None, None, None, Some(&mut len)) != ERROR_SUCCESS {
                return None;
            }
            let mut data = vec![0u8; len as usize];
            let status = RegQueryValueExW(
                self.0,
                &name,
                None,
                None,
                Some(data.as_mut_ptr()),
                Some(&mut len),
            );
            data.truncate(len as usize);
            (status == ERROR_SUCCESS).then_some(data)
        }
    }

    pub fn text(&self, name: &str) -> Option<String> {
        let units: Vec<u16> = self
            .bytes(name)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let text = from_wide(&units).trim().to_string();
        (!text.is_empty()).then_some(text)
    }

    pub fn number(&self, name: &str) -> Option<u32> {
        Some(u32::from_le_bytes(
            self.bytes(name)?.get(..4)?.try_into().ok()?,
        ))
    }
}

/// Whether NTFS records when files are opened. The low bit of the setting means "off".
pub fn tracks_opens() -> bool {
    Key::machine(r"SYSTEM\CurrentControlSet\Control\FileSystem")
        .and_then(|k| k.number("NtfsDisableLastAccessUpdate"))
        .is_none_or(|v| v & 1 == 0)
}

pub fn exe_path() -> Option<PathBuf> {
    std::env::current_exe().ok()
}
