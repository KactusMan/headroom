//! Carries out a cleanup. Every item is checked again here, at the moment it is removed, because
//! the drive may have changed since the scan.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::guard::{self, Refusal};
use crate::history::{Entry, Method, Run};
use crate::places::{Places, drive_letter, verbatim};
use crate::review::Item;
use crate::rules::{self, Group};
use crate::{recycle, sys};

#[derive(Clone, Debug, Serialize)]
pub struct Skipped {
    pub name: String,
    pub why: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Outcome {
    /// Deleted for good, so the space is free now.
    pub freed: u64,
    /// The part of `freed` that came from project folders.
    pub freed_projects: u64,
    /// In the Recycle Bin; the space comes back when it is emptied.
    pub recycled: u64,
    pub recycled_count: u64,
    pub skipped: Vec<Skipped>,
    #[serde(skip)]
    pub done_items: Vec<u32>,
    #[serde(skip)]
    pub entries: Vec<Entry>,
}

impl Outcome {
    pub fn run(&self) -> Option<Run> {
        (!self.entries.is_empty()).then(|| Run {
            when: sys::now(),
            entries: self.entries.clone(),
        })
    }
}

fn plain_error(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(32 | 33) => "in use".into(),
        Some(5) => "Windows denied access".into(),
        _ => e.to_string(),
    }
}

/// Permanently removes the files a cache rule found. Anything in use or changed is left alone.
pub fn caches(groups: &[&Group], out: &mut Outcome, mut tick: impl FnMut(&str)) {
    let running = sys::running();
    for group in groups {
        let blocked = rules::close_first(group.blockers, &running);
        if group.needs_admin || !blocked.is_empty() {
            let why = if group.needs_admin {
                "Needs administrator rights.".to_string()
            } else {
                format!("Close {} first.", blocked.join(" and "))
            };
            out.skipped.push(Skipped {
                name: group.title.into(),
                why,
            });
            continue;
        }
        let (mut freed, mut count) = (0u64, 0u64);
        let mut reasons: HashMap<String, u64> = HashMap::new();
        let mut folders = BTreeSet::new();
        // Checking a folder for links once is enough for all the files directly in it.
        let mut linked: HashMap<PathBuf, Result<(), Refusal>> = HashMap::new();
        for file in &group.files {
            let folder = file.path.parent().unwrap_or(&file.path).to_path_buf();
            let checked = guard::cache_file(&file.path, &group.folders).and_then(|()| {
                linked
                    .entry(folder.clone())
                    .or_insert_with(|| guard::no_links(&folder))
                    .clone()
            });
            if checked == Err(Refusal::Missing) {
                continue;
            }
            let result = checked.map_err(|r| r.to_string()).and_then(|()| {
                let target = verbatim(&file.path);
                let meta = match std::fs::symlink_metadata(&target) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                    other => other.map_err(|e| plain_error(&e))?,
                };
                if !meta.is_file() || meta.modified().map(sys::unix).unwrap_or(0) != file.modified {
                    return Err("changed since the scan".into());
                }
                std::fs::remove_file(&target)
                    .map_err(|e| plain_error(&e))
                    .map(|()| true)
            });
            match result {
                Ok(true) => {
                    freed += file.size;
                    count += 1;
                    folders.insert(folder);
                    if count.is_multiple_of(200) {
                        tick(group.title);
                    }
                }
                Ok(false) => {}
                Err(why) => *reasons.entry(why).or_default() += 1,
            }
        }
        remove_emptied(folders, &group.folders);
        out.freed += freed;
        if count > 0 {
            out.entries.push(Entry {
                name: group.title.into(),
                path: PathBuf::new(),
                size: freed,
                count,
                method: Method::Deleted,
            });
        }
        out.skipped
            .extend(reasons.into_iter().map(|(why, n)| Skipped {
                name: group.title.into(),
                why: format!(
                    "{n} file{} left alone: {why}.",
                    if n == 1 { "" } else { "s" }
                ),
            }));
        tick(group.title);
    }
}

/// Tidies folders this cleanup emptied. `remove_dir` refuses folders that still hold anything.
fn remove_emptied(folders: BTreeSet<PathBuf>, roots: &[PathBuf]) {
    for folder in folders.into_iter().rev() {
        let mut at = folder.as_path();
        while guard::cache_file(at, roots).is_ok() && std::fs::remove_dir(verbatim(at)).is_ok() {
            let Some(up) = at.parent() else { break };
            at = up;
        }
    }
}

/// Deletes folders a project can recreate, such as `node_modules`.
pub fn projects(items: &[&Item], places: &Places, out: &mut Outcome, mut tick: impl FnMut(&str)) {
    for item in items {
        match remove_project_folder(item, places) {
            Ok(()) => {
                out.freed += item.size;
                out.freed_projects += item.size;
                out.done_items.push(item.id);
                out.entries.push(Entry {
                    name: item.name.clone(),
                    path: item.path.clone(),
                    size: item.size,
                    count: 1,
                    method: Method::Deleted,
                });
            }
            Err(why) => out.skipped.push(Skipped {
                name: item.name.clone(),
                why,
            }),
        }
        tick(&item.name);
    }
}

fn remove_project_folder(item: &Item, places: &Places) -> Result<(), String> {
    guard::personal(&item.path, places).map_err(|r| r.to_string())?;
    guard::rebuildable(&item.path).map_err(|r| r.to_string())?;
    // Windows won't rename a folder while anything inside it is open. Renaming first means a running
    // dev server keeps the whole folder instead of losing half of it.
    let from = verbatim(&item.path);
    let mut name = from.file_name().unwrap_or_default().to_os_string();
    name.push(".headroom-removing");
    let aside = from.with_file_name(name);
    std::fs::rename(&from, &aside).map_err(|e| match e.raw_os_error() {
        Some(5 | 32) => {
            "Something is using it. Stop the project's dev server or editor and try again.".into()
        }
        _ => plain_error(&e),
    })?;
    // Links inside are removed as links; what they point to is left alone.
    std::fs::remove_dir_all(&aside).map_err(|e| {
        format!(
            "Partly removed. The rest is in {}: {}.",
            crate::places::shown(&aside),
            plain_error(&e)
        )
    })
}

fn unchanged(item: &Item) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(verbatim(&item.path))
        .map_err(|_| Refusal::Missing.to_string())?;
    let same_kind = meta.is_dir() == item.is_folder;
    let same_date =
        item.is_folder || meta.modified().map(sys::unix).unwrap_or(0) == item.usage.modified;
    if same_kind && same_date {
        Ok(())
    } else {
        Err("It changed since the scan, so it was left alone.".into())
    }
}

/// Moves a person's own files to the Recycle Bin. Never deletes them for good.
pub fn personal(
    items: &[&Item],
    places: &Places,
    out: &mut Outcome,
    mut tick: impl FnMut(&str) + Send,
) {
    let mut fits: Vec<&Item> = Vec::new();
    let mut room: HashMap<char, u64> = HashMap::new();
    for item in items {
        let Some(letter) = drive_letter(&item.path) else {
            continue;
        };
        // Overfilling the bin makes Windows discard its oldest contents, which nobody agreed to.
        let left = room.entry(letter).or_insert_with(|| {
            let bin = recycle::bin(letter);
            bin.capacity
                .map_or(u64::MAX, |c| c.saturating_sub(bin.size))
        });
        if item.size > *left {
            out.skipped.push(Skipped {
                name: item.name.clone(),
                why: "It won't fit in the Recycle Bin. Empty the bin first, or delete this one yourself.".into(),
            });
        } else {
            *left -= item.size;
            fits.push(item);
        }
    }
    let allow = |index: usize, path: &Path| {
        guard::personal(path, places).map_err(|r| r.to_string())?;
        unchanged(fits[index])?;
        match sys::open_in(path) {
            apps if !apps.is_empty() && !fits[index].is_folder => {
                Err(format!("It's open in {}.", apps.join(", ")))
            }
            _ => Ok(()),
        }
    };
    let paths = fits.iter().map(|i| i.path.clone()).collect();
    recycle::send(paths, allow, |index, result| {
        let item = fits[index];
        match result {
            Ok(()) => {
                out.recycled += item.size;
                out.recycled_count += 1;
                out.done_items.push(item.id);
                out.entries.push(Entry {
                    name: item.name.clone(),
                    path: item.path.clone(),
                    size: item.size,
                    count: 1,
                    method: Method::Recycled,
                });
            }
            Err(why) => out.skipped.push(Skipped {
                name: item.name.clone(),
                why,
            }),
        }
        tick(&item.name);
    });
}
