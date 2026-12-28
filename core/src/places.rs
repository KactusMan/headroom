//! Where Windows keeps things on this PC. Passed around explicitly so tests can point it elsewhere.

use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Places {
    pub profile: PathBuf,
    pub local: PathBuf,
    pub roaming: PathBuf,
    pub windows: PathBuf,
    pub program_data: PathBuf,
    /// Desktop, Documents, Downloads and so on, wherever they were moved to (often into OneDrive).
    pub personal: Vec<PathBuf>,
    pub downloads: PathBuf,
}

impl Places {
    pub fn detect() -> Self {
        let env = |key: &str, fallback: &str| {
            std::env::var_os(key).map_or_else(|| PathBuf::from(fallback), PathBuf::from)
        };
        let profile = dirs::home_dir().unwrap_or_else(|| env("USERPROFILE", r"C:\Users\Default"));
        let personal = [
            dirs::desktop_dir(),
            dirs::document_dir(),
            dirs::download_dir(),
            dirs::picture_dir(),
            dirs::video_dir(),
            dirs::audio_dir(),
        ]
        .into_iter()
        .flatten()
        .collect();
        Self {
            local: dirs::data_local_dir().unwrap_or_else(|| profile.join(r"AppData\Local")),
            roaming: dirs::data_dir().unwrap_or_else(|| profile.join(r"AppData\Roaming")),
            windows: env("SystemRoot", r"C:\Windows"),
            program_data: env("ProgramData", r"C:\ProgramData"),
            downloads: dirs::download_dir().unwrap_or_else(|| profile.join("Downloads")),
            personal,
            profile,
        }
    }
}

/// Lower-cased normal components. Windows paths compare without regard to case.
pub fn parts(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|c| match c {
            Component::Prefix(p) => Some(
                p.as_os_str()
                    .to_string_lossy()
                    .trim_start_matches(r"\\?\")
                    .to_lowercase(),
            ),
            Component::Normal(n) => Some(n.to_string_lossy().to_lowercase()),
            _ => None,
        })
        .collect()
}

/// True when `path` is `root` or somewhere below it.
pub fn within(path: &Path, root: &Path) -> bool {
    let (path, root) = (parts(path), parts(root));
    !root.is_empty() && path.len() >= root.len() && path[..root.len()] == root[..]
}

pub fn same(a: &Path, b: &Path) -> bool {
    parts(a) == parts(b)
}

/// The `\\?\` form, which lifts the 260-character limit and stops Windows rewriting odd names.
pub fn verbatim(path: &Path) -> PathBuf {
    let text = path.as_os_str().to_string_lossy();
    if text.starts_with(r"\\") {
        path.to_path_buf()
    } else {
        PathBuf::from(format!(r"\\?\{text}"))
    }
}

/// The everyday spelling of a path, without the `\\\\?\\` prefix.
pub fn shown(path: &Path) -> String {
    path.to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_string()
}

pub fn drive_letter(path: &Path) -> Option<char> {
    let first = parts(path).into_iter().next()?;
    let mut chars = first.chars();
    match (chars.next(), chars.next(), chars.next()) {
        (Some(c), Some(':'), None) if c.is_ascii_alphabetic() => Some(c.to_ascii_uppercase()),
        _ => None,
    }
}
