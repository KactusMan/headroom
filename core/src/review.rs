//! Suggestions a person has to decide on: big files nobody has opened in a while, old installers,
//! abandoned downloads, and project folders that can be rebuilt.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::guard;
use crate::places::{Places, parts, verbatim, within};
use crate::scan::{Rebuildable, Tree};
use crate::sys;
use crate::usage::{Evidence, Recent, Times, Usage, judge};

/// Anything used more recently than this is never suggested.
const MIN_IDLE_DAYS: i64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Video,
    Audio,
    Picture,
    Archive,
    Installer,
    DiscImage,
    Document,
    Download,
    Log,
    Project,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Likely,
    Check,
}

#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub id: u32,
    pub path: PathBuf,
    pub name: String,
    pub folder: String,
    pub kind: Kind,
    pub size: u64,
    pub is_folder: bool,
    pub usage: Usage,
    pub confidence: Confidence,
    /// Why it was suggested, in plain words.
    pub reason: String,
    /// Things to weigh before deleting.
    pub cautions: Vec<&'static str>,
}

pub fn kind_of(ext: &str) -> Option<Kind> {
    Some(match ext {
        "mp4" | "mkv" | "mov" | "avi" | "wmv" | "webm" | "m4v" | "flv" | "mpg" | "mpeg" | "ts"
        | "mts" => Kind::Video,
        "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" | "wma" | "aiff" => Kind::Audio,
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "tif" | "tiff" | "heic" | "raw" | "cr2"
        | "cr3" | "nef" | "arw" | "dng" | "psd" | "psb" | "ai" | "eps" => Kind::Picture,
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "xz" | "bz2" => Kind::Archive,
        "exe" | "msi" | "msix" | "msixbundle" | "appx" | "appxbundle" => Kind::Installer,
        "iso" | "img" | "dmg" => Kind::DiscImage,
        "pdf" | "doc" | "docx" | "ppt" | "pptx" | "xls" | "xlsx" | "csv" | "epub" => Kind::Document,
        "crdownload" | "part" | "partial" => Kind::Download,
        "log" | "dmp" | "etl" => Kind::Log,
        _ => return None,
    })
}

fn months(days: i64) -> String {
    match days {
        ..60 => format!("{days} days"),
        60..730 => format!("{} months", days / 30),
        _ => format!("{} years", days / 365),
    }
}

fn reason(kind: Kind, usage: &Usage, unpacked: bool) -> String {
    let idle = months(usage.idle_days);
    let use_text = match usage.evidence {
        Evidence::NeverOpened => format!("No sign it's been opened since it was saved {idle} ago."),
        Evidence::OpenedByYou => format!("You last opened it {idle} ago."),
        Evidence::Read => format!("Nothing has opened it for {idle}."),
        Evidence::ChangesOnly => {
            format!("Not changed for {idle}. Windows isn't recording opens on this drive.")
        }
    };
    match kind {
        Kind::Installer => {
            format!("Installer. Once the app is installed you don't need this file. {use_text}")
        }
        Kind::Download => {
            format!("A download that never finished, so it can't be opened. Started {idle} ago.")
        }
        Kind::Archive if unpacked => {
            format!("Already unpacked: a folder with the same name sits next to it. {use_text}")
        }
        Kind::Log => format!("A record an app wrote about its own activity. {use_text}"),
        _ => use_text,
    }
}

/// Dates straight from the file. Folder listings can lag behind for the last-read time.
/// Reading them does not count as opening the file.
fn fresh_times(path: &Path, listed: Times) -> Times {
    let Ok(meta) = std::fs::metadata(verbatim(path)) else {
        return listed;
    };
    let time = |t: std::io::Result<std::time::SystemTime>, old| t.map(sys::unix).unwrap_or(old);
    Times {
        created: time(meta.created(), listed.created),
        modified: time(meta.modified(), listed.modified),
        accessed: time(meta.accessed(), listed.accessed),
    }
}

/// `tracked`: whether last-read times on this drive can be believed.
pub fn suggest(
    tree: &Tree,
    places: &Places,
    recent: &Recent,
    tracked: bool,
    now: i64,
) -> Vec<Item> {
    let mut items = Vec::new();
    for file in &tree.files {
        let folder = tree.path(file.dir);
        let path = folder.join(&*file.name);
        let ext = guard::extension(&path);
        let Some(kind) = kind_of(&ext) else { continue };
        // A program outside Downloads or the desktop is probably in use, not an installer.
        if kind == Kind::Installer
            && !within(&path, &places.downloads)
            && !places
                .personal
                .iter()
                .any(|p| within(&path, p) && p.ends_with("Desktop"))
        {
            continue;
        }
        if guard::personal_location(&path, places).is_err()
            || hidden_folder(&path)
            || tree.in_program(file.dir, places)
        {
            continue;
        }
        let usage = judge(
            fresh_times(&path, file.times),
            recent.opened(&path),
            tracked,
            now,
        );
        if usage.idle_days < MIN_IDLE_DAYS {
            continue;
        }
        let unpacked =
            kind == Kind::Archive && folder.join(path.file_stem().unwrap_or_default()).is_dir();
        let mut cautions = Vec::new();
        if tree.in_project(file.dir) {
            cautions.push("It's inside a code project that may need it.");
        }
        if parts(&path).iter().any(|p| p.starts_with("onedrive")) {
            cautions.push("It's in OneDrive, so deleting it also removes it from the cloud and your other devices.");
        }
        if matches!(
            kind,
            Kind::Picture | Kind::Video | Kind::Audio | Kind::Document
        ) {
            cautions.push(
                "Only you know if it matters. Make sure you have a copy if it can't be replaced.",
            );
        }
        let backup = is_backup(&path);
        if backup {
            cautions.push("It looks like a backup. Those are meant to sit unopened, so check you have a newer one first.");
        }
        let easy = matches!(kind, Kind::Installer | Kind::Download | Kind::Log) || unpacked;
        let unused = usage.evidence == Evidence::NeverOpened && usage.idle_days >= 180;
        let in_shared_place = cautions
            .iter()
            .any(|c| c.contains("project") || c.contains("OneDrive"));
        items.push(Item {
            id: 0,
            name: file.name.to_string(),
            folder: folder.display().to_string(),
            kind,
            size: file.size,
            is_folder: false,
            confidence: if (easy || unused) && !in_shared_place && !backup {
                Confidence::Likely
            } else {
                Confidence::Check
            },
            reason: reason(kind, &usage, unpacked),
            usage,
            cautions,
            path,
        });
    }
    items.sort_by_key(|i| std::cmp::Reverse(i.size));
    for (id, item) in items.iter_mut().enumerate() {
        item.id = id as u32;
    }
    items
}

/// Going unopened is normal for a backup, so it says nothing about whether it's still wanted.
fn is_backup(path: &Path) -> bool {
    parts(path).iter().any(|p| {
        ["backup", "back up", "back-up"]
            .iter()
            .any(|w| p.contains(w))
    })
}

/// Dot-folders such as `.vscode` hold tool data, not things a person saved.
fn hidden_folder(path: &Path) -> bool {
    let names = parts(path);
    names[1..names.len() - 1]
        .iter()
        .any(|n| n.starts_with('.') || n == "node_modules")
}

/// Numbers for project folders start here, so they never clash with files.
const FIRST_PROJECT: u32 = 1_000_000;

/// Every folder a project can recreate, whether or not it's in use. Longest unused first.
pub fn projects(tree: &Tree, places: &Places, now: i64) -> Vec<Item> {
    let mut items = Vec::new();
    for (id, dir) in tree.dirs.iter().enumerate() {
        let Some(what) = dir.rebuildable else {
            continue;
        };
        let path = tree.path(id as u32);
        let project = &tree.dirs[dir.parent as usize];
        let project_path = tree.path(dir.parent);
        if dir.size < 5 << 20
            || guard::personal_location(&path, places).is_err()
            || hidden_folder(&path)
            || tree.in_program(dir.parent, places)
        {
            continue;
        }
        // Running or building a project counts as using it, even when no code was edited.
        let modified = tree
            .children(dir.parent)
            .iter()
            .map(|&c| &tree.dirs[c as usize])
            .filter(|d| d.rebuildable.is_some())
            .map(|d| d.modified)
            .fold(project.modified, i64::max);
        let idle_days = ((now - modified) / 86_400).max(0);
        let (label, command) = match what {
            Rebuildable::NodeModules => ("Downloaded packages", "npm install"),
            Rebuildable::NextBuild => ("Build output", "npm run build"),
            Rebuildable::RustTarget => ("Build output", "cargo build"),
            Rebuildable::GradleBuild => ("Build output", "gradlew build"),
            Rebuildable::PythonEnv => ("A Python environment", "pip install"),
            Rebuildable::ComposerVendor => ("Downloaded packages", "composer install"),
        };
        let project_name = project_path.file_name().map_or_else(
            || project_path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        items.push(Item {
            id: 0,
            name: format!("{project_name} \u{203a} {}", dir.name),
            folder: project_path.display().to_string(),
            kind: Kind::Project,
            size: dir.size,
            is_folder: true,
            usage: Usage {
                evidence: Evidence::ChangesOnly,
                last_used: modified,
                idle_days,
                saved: modified,
                modified,
                read: None,
                opened: None,
            },
            confidence: if idle_days >= 90 { Confidence::Likely } else { Confidence::Check },
            reason: format!(
                "{label} for a project you haven't worked on in {}. Your own code isn't included; \"{command}\" brings this folder back.",
                months(idle_days)
            ),
            cautions: vec![match what {
                Rebuildable::NodeModules | Rebuildable::PythonEnv | Rebuildable::ComposerVendor => "You'll need internet to download it again, and any hand edits inside are lost.",
                _ => "The next build takes longer. Copy out anything you still want to run from here.",
            }],
            path,
        });
    }
    items.sort_by_key(|i| {
        (
            std::cmp::Reverse(i.usage.idle_days),
            std::cmp::Reverse(i.size),
        )
    });
    for (id, item) in items.iter_mut().enumerate() {
        item.id = FIRST_PROJECT + id as u32;
    }
    items
}
