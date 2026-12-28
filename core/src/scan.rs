//! Walks a whole drive in parallel and keeps a compact tree of folder sizes plus the files worth a look.
//!
//! Listing a folder already returns every file's size and dates, so no file is ever opened. That keeps
//! it quick and, importantly, does not disturb the last-read times used as evidence.

use std::ffi::OsStr;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};

use crate::places::{Places, same, verbatim};
use crate::sys;
use crate::usage::Times;

/// Files at least this big are remembered individually.
pub const BIG: u64 = 20 << 20;
const SMALLER_BUT_NOTABLE: u64 = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rebuildable {
    NodeModules,
    NextBuild,
    RustTarget,
    PythonEnv,
    GradleBuild,
    ComposerVendor,
}

#[derive(Clone, Debug)]
pub struct Dir {
    pub name: Box<str>,
    pub parent: u32,
    pub size: u64,
    pub files: u64,
    /// Newest change below here, not counting rebuildable folders.
    pub modified: i64,
    /// Holds `.dll` files, so it is part of an installed or unpacked program.
    pub program: bool,
    pub project: bool,
    pub rebuildable: Option<Rebuildable>,
}

#[derive(Clone, Debug)]
pub struct BigFile {
    pub dir: u32,
    pub name: Box<str>,
    pub size: u64,
    pub times: Times,
}

#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    pub cancel: AtomicBool,
    pub current: Mutex<String>,
}

pub struct Tree {
    pub root: PathBuf,
    pub dirs: Vec<Dir>,
    pub files: Vec<BigFile>,
    pub unreadable: u64,
    children: Vec<Vec<u32>>,
}

struct Job {
    id: u32,
    path: PathBuf,
    in_rebuildable: bool,
}

#[derive(Default)]
struct Found {
    dirs: Vec<(u32, Dir)>,
    files: Vec<BigFile>,
    unreadable: u64,
}

fn notable(name: &OsStr, size: u64) -> bool {
    size >= BIG
        || size >= SMALLER_BUT_NOTABLE
            && Path::new(name).extension().is_some_and(|e| {
                ["exe", "msi", "msix", "crdownload", "part"]
                    .iter()
                    .any(|x| e.eq_ignore_ascii_case(x))
            })
}

fn read(
    job: Job,
    info: Dir,
    next: &AtomicU32,
    progress: &Progress,
    out: &mut Found,
) -> Vec<(Job, Dir)> {
    let mut dir = info;
    let mut below: Vec<(PathBuf, Box<str>)> = Vec::new();
    let (mut npm, mut cargo, mut bytes, mut count) = (false, false, 0u64, 0u64);
    let (mut python, mut gradle, mut composer) = (false, false, false);
    match std::fs::read_dir(&job.path) {
        Err(_) => out.unreadable += 1,
        Ok(entries) => {
            for entry in entries.flatten() {
                let (Ok(kind), Ok(meta)) = (entry.file_type(), entry.metadata()) else {
                    continue;
                };
                // Junctions and symlinks point at things counted elsewhere.
                if kind.is_symlink() {
                    continue;
                }
                let name = entry.file_name();
                let text: Box<str> = name.to_string_lossy().into();
                if kind.is_dir() {
                    dir.project |= &*text == ".git";
                    below.push((entry.path(), text));
                    continue;
                }
                let size = sys::size_on_disk(&entry.path(), meta.len(), meta.file_attributes());
                let time =
                    |t: std::io::Result<std::time::SystemTime>| t.map(sys::unix).unwrap_or(0);
                let modified = time(meta.modified());
                bytes += size;
                count += 1;
                dir.modified = dir.modified.max(modified);
                npm |= text.eq_ignore_ascii_case("package.json");
                match &*text.to_ascii_lowercase() {
                    "cargo.toml" => cargo = true,
                    "requirements.txt" | "pyproject.toml" => python = true,
                    "build.gradle" | "build.gradle.kts" => gradle = true,
                    // Without the lock file a reinstall could bring different versions.
                    "composer.lock" => composer = true,
                    _ => {}
                }
                dir.program |= Path::new(&name)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("dll"));
                if notable(&name, size) && !job.in_rebuildable {
                    out.files.push(BigFile {
                        dir: job.id,
                        name: text,
                        size,
                        times: Times {
                            created: time(meta.created()),
                            modified,
                            accessed: time(meta.accessed()),
                        },
                    });
                }
            }
        }
    }
    dir.project |= npm || cargo || python || gradle || composer;
    dir.size = bytes;
    dir.files = count;
    progress.files.fetch_add(count, Relaxed);
    progress.bytes.fetch_add(bytes, Relaxed);
    out.dirs.push((job.id, dir));

    let first = next.fetch_add(below.len() as u32, Relaxed);
    below
        .into_iter()
        .zip(first..)
        .map(|((path, name), id)| {
            let rebuildable = match name.to_lowercase().as_str() {
                _ if job.in_rebuildable => None,
                "node_modules" if npm => Some(Rebuildable::NodeModules),
                ".next" if npm => Some(Rebuildable::NextBuild),
                "target" if cargo && path.join("CACHEDIR.TAG").is_file() => {
                    Some(Rebuildable::RustTarget)
                }
                "build" if gradle => Some(Rebuildable::GradleBuild),
                "vendor" if composer => Some(Rebuildable::ComposerVendor),
                _ if python && path.join("pyvenv.cfg").is_file() => Some(Rebuildable::PythonEnv),
                _ => None,
            };
            let dir = Dir {
                name,
                parent: job.id,
                size: 0,
                files: 0,
                modified: 0,
                program: false,
                project: false,
                rebuildable,
            };
            (
                Job {
                    id,
                    path,
                    in_rebuildable: job.in_rebuildable || rebuildable.is_some(),
                },
                dir,
            )
        })
        .collect()
}

/// Returns `None` if cancelled.
pub fn walk(root: &Path, progress: &Progress) -> Option<Tree> {
    let next = AtomicU32::new(1);
    let top = Dir {
        name: root.to_string_lossy().into(),
        parent: 0,
        size: 0,
        files: 0,
        modified: 0,
        program: false,
        project: false,
        rebuildable: None,
    };
    let start = Job {
        id: 0,
        path: verbatim(root),
        in_rebuildable: false,
    };
    // (waiting folders, workers currently busy)
    let queue = Mutex::new((vec![(start, top)], 0usize));
    let wake = Condvar::new();
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(8);

    let results: Vec<Found> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut out = Found::default();
                    loop {
                        let mut state = queue.lock().unwrap();
                        let (job, dir) = loop {
                            if progress.cancel.load(Relaxed) {
                                wake.notify_all();
                                return out;
                            }
                            if let Some(work) = state.0.pop() {
                                state.1 += 1;
                                break work;
                            }
                            if state.1 == 0 {
                                wake.notify_all();
                                return out;
                            }
                            state = wake.wait(state).unwrap();
                        };
                        drop(state);
                        if job.id.is_multiple_of(64) {
                            *progress.current.lock().unwrap() = job
                                .path
                                .to_string_lossy()
                                .trim_start_matches(r"\\?\")
                                .to_string();
                        }
                        let more = read(job, dir, &next, progress, &mut out);
                        let mut state = queue.lock().unwrap();
                        state.0.extend(more);
                        state.1 -= 1;
                        drop(state);
                        wake.notify_all();
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("scan worker panicked"))
            .collect()
    });
    if progress.cancel.load(Relaxed) {
        return None;
    }

    let (mut dirs, mut files, mut unreadable) = (Vec::new(), Vec::new(), 0);
    for found in results {
        dirs.extend(found.dirs);
        files.extend(found.files);
        unreadable += found.unreadable;
    }
    dirs.sort_unstable_by_key(|(id, _)| *id);
    let mut dirs: Vec<Dir> = dirs.into_iter().map(|(_, d)| d).collect();

    // A child's id is always higher than its parent's, so one backwards pass totals the whole tree.
    let mut children = vec![Vec::new(); dirs.len()];
    for id in (1..dirs.len()).rev() {
        let (size, count, modified, parent) = (
            dirs[id].size,
            dirs[id].files,
            dirs[id].modified,
            dirs[id].parent as usize,
        );
        let counts_as_activity = dirs[id].rebuildable.is_none();
        let up = &mut dirs[parent];
        up.size += size;
        up.files += count;
        if counts_as_activity {
            up.modified = up.modified.max(modified);
        }
        children[parent].push(id as u32);
    }
    Some(Tree {
        root: root.to_path_buf(),
        dirs,
        files,
        unreadable,
        children,
    })
}

impl Tree {
    pub fn path(&self, mut id: u32) -> PathBuf {
        let mut names = Vec::new();
        while id != 0 {
            let dir = &self.dirs[id as usize];
            names.push(&*dir.name);
            id = dir.parent;
        }
        let mut path = self.root.clone();
        path.extend(names.into_iter().rev());
        path
    }

    pub fn children(&self, id: u32) -> &[u32] {
        self.children.get(id as usize).map_or(&[], Vec::as_slice)
    }

    pub fn find(&self, path: &Path) -> Option<u32> {
        let relative = path.strip_prefix(&self.root).ok()?;
        relative.iter().try_fold(0u32, |id, name| {
            let name = name.to_string_lossy();
            self.children(id)
                .iter()
                .copied()
                .find(|&c| self.dirs[c as usize].name.eq_ignore_ascii_case(&name))
        })
    }

    fn climb(&self, id: u32) -> impl Iterator<Item = (u32, &Dir)> {
        let mut at = Some(id);
        std::iter::from_fn(move || {
            let id = at?;
            let dir = &self.dirs[id as usize];
            at = (id != 0).then_some(dir.parent);
            Some((id, dir))
        })
    }

    pub fn inside(&self, id: u32, top: u32) -> bool {
        self.climb(id).any(|(at, _)| at == top)
    }

    /// Whether a folder sits inside a program. A stray `.dll` in Downloads must not count, so the
    /// search stops at the person's main folders.
    pub fn in_program(&self, id: u32, places: &Places) -> bool {
        for (id, dir) in self.climb(id) {
            if id == 0 {
                break;
            }
            let path = self.path(id);
            if same(&path, &places.profile) || places.personal.iter().any(|p| same(p, &path)) {
                break;
            }
            if dir.program {
                return true;
            }
        }
        false
    }

    pub fn in_project(&self, id: u32) -> bool {
        self.climb(id).any(|(id, dir)| id != 0 && dir.project)
    }
}
