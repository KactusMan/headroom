//! A plain-text record of every cleanup, one JSON object per line.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    Recycled,
    Deleted,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    /// Where it was. Empty for cache groups, which can't be put back.
    pub path: PathBuf,
    pub size: u64,
    pub count: u64,
    pub method: Method,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Run {
    pub when: i64,
    pub entries: Vec<Entry>,
}

pub struct History(PathBuf);

impl History {
    pub fn at(folder: &Path) -> Self {
        Self(folder.join("history.jsonl"))
    }

    pub fn add(&self, run: &Run) -> std::io::Result<()> {
        if let Some(folder) = self.0.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut file = OpenOptions::new().create(true).append(true).open(&self.0)?;
        let mut line = serde_json::to_vec(run)?;
        line.push(b'\n');
        file.write_all(&line)
    }

    /// Newest first. A damaged line is skipped rather than hiding the rest.
    pub fn runs(&self) -> Vec<Run> {
        let Ok(file) = File::open(&self.0) else {
            return Vec::new();
        };
        let mut runs: Vec<Run> = BufReader::new(file)
            .lines()
            .map_while(Result::ok)
            .filter_map(|line| serde_json::from_str(&line).ok())
            .collect();
        runs.reverse();
        runs
    }

    /// Only things this program recycled may be put back through it.
    pub fn recycled(&self, path: &Path) -> bool {
        self.runs()
            .iter()
            .flat_map(|r| &r.entries)
            .any(|e| e.method == Method::Recycled && e.path == path)
    }
}
