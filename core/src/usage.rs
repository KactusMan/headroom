//! Answers "has anyone actually used this file?" and says how sure we are.
//!
//! Three signals, strongest first:
//! 1. Windows' Recent Items list: a person opened the file from the shell.
//! 2. The NTFS last-read time: *something* read it, perhaps only a virus scanner. A recent value proves
//!    little, but an old value is solid proof that nothing has touched the file since.
//! 3. Created and modified times: when it arrived or last changed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::places::{Places, parts};
use crate::sys;

const DAY: i64 = 86_400;

#[derive(Clone, Copy, Debug, Default)]
pub struct Times {
    pub created: i64,
    pub modified: i64,
    pub accessed: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    /// Nothing has read it since around the time it was saved.
    NeverOpened,
    /// It is in the Recent Items list.
    OpenedByYou,
    /// Something read it; that may have been a background program.
    Read,
    /// Windows is not recording opens on this drive, so only saves and changes are known.
    ChangesOnly,
}

#[derive(Clone, Debug, Serialize)]
pub struct Usage {
    pub evidence: Evidence,
    pub last_used: i64,
    pub idle_days: i64,
    pub saved: i64,
    pub modified: i64,
    pub read: Option<i64>,
    pub opened: Option<i64>,
}

/// `tracked` is false when last-read times cannot be believed (feature off, or not an NTFS drive).
pub fn judge(times: Times, opened: Option<i64>, tracked: bool, now: i64) -> Usage {
    let settled = times.created.max(times.modified);
    let read = tracked.then_some(times.accessed);
    let last_used = settled.max(opened.unwrap_or(0)).max(read.unwrap_or(0));
    let evidence = match (opened, read) {
        // Windows only updates the read time about hourly, and saving a file counts as a read,
        // so reads within a day of the last save cannot be told apart from the save itself.
        (Some(opened), read) if read.is_none_or(|r| opened + DAY >= r) => Evidence::OpenedByYou,
        (_, Some(read)) if read > settled + DAY => Evidence::Read,
        (Some(_), _) => Evidence::OpenedByYou,
        (None, Some(_)) => Evidence::NeverOpened,
        (None, None) => Evidence::ChangesOnly,
    };
    Usage {
        evidence,
        last_used,
        idle_days: ((now - last_used) / DAY).max(0),
        saved: times.created,
        modified: times.modified,
        read,
        opened,
    }
}

/// Files opened through Windows, with the time each was last opened.
pub struct Recent(HashMap<Vec<String>, i64>);

impl Recent {
    pub fn load(places: &Places) -> Self {
        let folder = places.roaming.join(r"Microsoft\Windows\Recent");
        let mut map = HashMap::new();
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path
                .extension()
                .is_none_or(|e| !e.eq_ignore_ascii_case("lnk"))
            {
                continue;
            }
            // The shortcut is rewritten each time the file is opened, so its date is the open date.
            let Ok(when) = entry.metadata().and_then(|m| m.modified()) else {
                continue;
            };
            if let Some(target) = std::fs::read(&path).ok().and_then(|b| link_target(&b)) {
                let slot = map.entry(parts(&target)).or_insert(0);
                *slot = sys::unix(when).max(*slot);
            }
        }
        Self(map)
    }

    pub fn opened(&self, path: &Path) -> Option<i64> {
        self.0.get(&parts(path)).copied()
    }
}

/// Reads the local target path out of a `.lnk` file ([MS-SHLLINK], LinkInfo section).
pub fn link_target(data: &[u8]) -> Option<PathBuf> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| {
        Some(u32::from_le_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
    };
    const HEADER: usize = 0x4C;
    if u32_at(0)? != HEADER {
        return None;
    }
    let flags = u32_at(20)?;
    let mut info = HEADER;
    if flags & 1 != 0 {
        info += 2 + usize::from(u16_at(info)?);
    }
    if flags & 2 == 0 || u32_at(info + 8)? & 1 == 0 {
        return None;
    }
    let ansi = |at: usize| -> Option<String> {
        let rest = data.get(at..)?;
        let end = rest.iter().position(|&b| b == 0)?;
        Some(String::from_utf8_lossy(&rest[..end]).into_owned())
    };
    let unicode = |at: usize| -> Option<String> {
        let units: Vec<u16> = data
            .get(at..)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|&c| c != 0)
            .collect();
        String::from_utf16(&units).ok()
    };
    let text = if u32_at(info + 4)? >= 0x24 {
        unicode(info + u32_at(info + 28)?)? + &unicode(info + u32_at(info + 32)?)?
    } else {
        ansi(info + u32_at(info + 16)?)? + &ansi(info + u32_at(info + 24)?)?
    };
    (!text.is_empty()).then(|| PathBuf::from(text))
}
