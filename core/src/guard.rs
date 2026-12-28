//! The last word on whether a path may be removed. Suggestions can be wrong; this must not be.
//!
//! It fails closed: anything it does not positively recognise as removable is refused.

use std::fmt;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use crate::places::{Places, drive_letter, parts, same, verbatim, within};
use crate::sys;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotAbsolute,
    LinkInPath,
    OutsideCache,
    System,
    AppData,
    WholeFolder,
    Sensitive,
    ProgramFile,
    Headroom,
    Missing,
    NotRebuildable,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAbsolute => "The path isn't a plain location on a local drive.",
            Self::LinkInPath => "The path goes through a link to somewhere else.",
            Self::OutsideCache => "It isn't inside a known cache folder.",
            Self::System => "It belongs to Windows or an installed program.",
            Self::AppData => "Apps keep their settings and data here.",
            Self::WholeFolder => "It's one of your main folders, not a single item.",
            Self::Sensitive => "It could hold passwords, mail or a whole virtual machine.",
            Self::ProgramFile => "Programs need files of this type to run.",
            Self::Headroom => "Headroom is running from here.",
            Self::NotRebuildable => "The project file that could bring it back is gone.",
            Self::Missing => "It's no longer there.",
        })
    }
}

/// Files that must never be suggested, however old they look.
const SENSITIVE: &[&str] = &[
    "kdbx", "kdb", "pst", "ost", "pfx", "p12", "pem", "key", "ppk", "wallet", "keystore", "jks",
    "gpg", "vhd", "vhdx", "vmdk", "vdi", "qcow2", "avhdx", "sqlite", "sqlite3", "db", "mdf", "ldf",
    "ibd",
];
const PROGRAM: &[&str] = &["dll", "sys", "drv", "ocx", "lib", "so", "node", "pyd"];

/// Folder names that mean "not yours to clean", at any depth.
const SYSTEM_NAMES: &[&str] = &[
    "windows",
    "windows.old",
    "program files",
    "program files (x86)",
    "programdata",
    "perflogs",
    "recovery",
    "boot",
    "efi",
    "system volume information",
    "msocache",
    "windowsapps",
    "xboxgames",
    "steamapps",
    "steamlibrary",
    "epic games",
    "riot games",
    "xampp",
    "laragon",
    "wamp64",
];

pub fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Rejects relative paths, `..`, network shares and device paths.
fn plain(path: &Path) -> Result<(), Refusal> {
    let tidy = path.has_root()
        && drive_letter(path).is_some()
        && !path.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        // `C:file` streams (`name:stream`) and wildcards are never produced by a scan.
        && !parts(path).iter().skip(1).any(|p| p.contains([':', '*', '?', '/']));
    if tidy {
        Ok(())
    } else {
        Err(Refusal::NotAbsolute)
    }
}

/// A junction or symlink anywhere on the way could send a deletion to a different place entirely.
pub fn no_links(path: &Path) -> Result<(), Refusal> {
    for step in path.ancestors().filter(|p| p.parent().is_some()) {
        let meta = std::fs::symlink_metadata(verbatim(step)).map_err(|_| Refusal::Missing)?;
        if meta.file_type().is_symlink() {
            return Err(Refusal::LinkInPath);
        }
    }
    Ok(())
}

/// For regenerable files: must sit strictly inside one of the cache folders its rule names.
pub fn cache_file(path: &Path, roots: &[PathBuf]) -> Result<(), Refusal> {
    plain(path)?;
    if roots
        .iter()
        .any(|root| parts(root).len() >= 3 && within(path, root) && !same(path, root))
    {
        Ok(())
    } else {
        Err(Refusal::OutsideCache)
    }
}

/// Location rules for a person's own file or folder. Does not touch the disk, so scans can use it freely.
pub fn personal_location(path: &Path, places: &Places) -> Result<(), Refusal> {
    plain(path)?;
    let names = parts(path);
    if names.len() < 2 {
        return Err(Refusal::WholeFolder);
    }
    if names[1..]
        .iter()
        .any(|n| SYSTEM_NAMES.contains(&n.as_str()) || n.starts_with('$'))
        || within(path, &places.windows)
        || within(path, &places.program_data)
    {
        return Err(Refusal::System);
    }
    if names[1..].iter().any(|n| n == "appdata")
        || within(path, &places.local)
        || within(path, &places.roaming)
    {
        return Err(Refusal::AppData);
    }
    // Neither a main folder itself, nor anything that contains one.
    let main = places
        .personal
        .iter()
        .chain([&places.profile, &places.downloads]);
    if main.into_iter().any(|m| within(m, path)) || names[1] == "users" && names.len() <= 3 {
        return Err(Refusal::WholeFolder);
    }
    if sys::exe_path().is_some_and(|exe| within(&exe, path)) {
        return Err(Refusal::Headroom);
    }
    let ext = extension(path);
    if SENSITIVE.contains(&ext.as_str())
        || names
            .iter()
            .any(|n| matches!(n.as_str(), ".ssh" | ".gnupg" | ".aws" | ".git"))
    {
        return Err(Refusal::Sensitive);
    }
    if PROGRAM.contains(&ext.as_str()) {
        return Err(Refusal::ProgramFile);
    }
    Ok(())
}

/// Confirms, on the disk, that a folder still has the file next to it that can bring it back.
pub fn rebuildable(path: &Path) -> Result<(), Refusal> {
    let project = path.parent().ok_or(Refusal::WholeFolder)?;
    let has = |name: &str| project.join(name).is_file();
    let ok = match parts(path).last().map(String::as_str) {
        Some("node_modules" | ".next") => has("package.json"),
        Some("target") => has("Cargo.toml") && path.join("CACHEDIR.TAG").is_file(),
        Some("build") => has("build.gradle") || has("build.gradle.kts"),
        Some("vendor") => has("composer.lock"),
        _ => {
            path.join("pyvenv.cfg").is_file() && (has("requirements.txt") || has("pyproject.toml"))
        }
    };
    if ok {
        Ok(())
    } else {
        Err(Refusal::NotRebuildable)
    }
}

/// The full check made immediately before a person's own file or folder goes to the Recycle Bin.
pub fn personal(path: &Path, places: &Places) -> Result<(), Refusal> {
    personal_location(path, places)?;
    no_links(path)?;
    let meta = std::fs::symlink_metadata(verbatim(path)).map_err(|_| Refusal::Missing)?;
    if meta.file_attributes() & sys::ATTR_SYSTEM != 0 {
        return Err(Refusal::System);
    }
    Ok(())
}
