//! One finished scan and everything derived from it. The window refers to items by number only.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::apps::{self, App};
use crate::clean::{self, Outcome};
use crate::explain::{self, About};
use crate::places::{Places, within};
use crate::recycle::{self, Bin};
use crate::review::{self, Item};
use crate::rules::{self, Group};
use crate::scan::{self, Progress, Tree};
use crate::sys::{self, Drive};
use crate::usage::Recent;

pub struct Session {
    pub drive: Drive,
    pub tree: Tree,
    pub places: Places,
    pub groups: Vec<Group>,
    pub items: Vec<Item>,
    pub projects: Vec<Item>,
    pub apps: Vec<App>,
    pub tracked: bool,
    pub finished: i64,
    breakdown: Breakdown,
}

/// Where the used space goes. The parts always add up to what Windows reports as used.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Breakdown {
    pub system: u64,
    pub apps: u64,
    pub app_data: u64,
    pub yours: u64,
}

/// Large things only Windows should remove.
#[derive(Debug, Serialize)]
pub struct Managed {
    pub id: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    pub size: u64,
}

#[derive(Serialize)]
pub struct Report<'a> {
    pub drive: &'a Drive,
    pub breakdown: Breakdown,
    pub groups: &'a [Group],
    pub items: &'a [Item],
    pub projects: &'a [Item],
    pub apps: &'a [App],
    pub managed: Vec<Managed>,
    pub bin: Bin,
    pub tracked: bool,
    pub admin: bool,
    pub finished: i64,
    pub files: u64,
    pub unreadable: u64,
}

#[derive(Serialize)]
pub struct Row {
    /// Set for folders that can be opened.
    pub dir: Option<u32>,
    pub name: String,
    pub size: u64,
    pub files: u64,
    pub modified: i64,
    pub about: Option<About>,
}

#[derive(Serialize)]
pub struct Listing {
    pub trail: Vec<(u32, String)>,
    pub about: Option<About>,
    pub size: u64,
    pub rows: Vec<Row>,
}

impl Session {
    /// Returns `None` if the scan was cancelled or the drive went away.
    pub fn scan(letter: char, places: Places, progress: &Progress) -> Option<Self> {
        let root = PathBuf::from(format!(r"{letter}:\"));
        let tree = scan::walk(&root, progress)?;
        let drive = sys::drive(letter)?;
        let tracked = drive.format == "NTFS" && sys::tracks_opens();
        let now = sys::now();
        let items = review::suggest(&tree, &places, &Recent::load(&places), tracked, now);
        let breakdown = Self::measure(&tree, &places, &drive);
        let groups = rules::groups(&places, letter, sys::is_admin());
        let mut apps = apps::installed(&tree, letter, tracked);
        date_by_traces(&mut apps, &groups);
        // Installed programs ship folders like `vendor` too, and nothing would bring those back.
        let mut projects = review::projects(&tree, &places, now);
        projects.retain(|p| {
            !apps
                .iter()
                .filter_map(|a| a.home.as_deref())
                .any(|home| within(&p.path, home))
        });
        Some(Self {
            breakdown,
            groups,
            apps,
            projects,
            items,
            drive,
            tree,
            places,
            tracked,
            finished: now,
        })
    }

    fn size_of(&self, path: &Path) -> u64 {
        size_of(&self.tree, path)
    }

    fn measure(tree: &Tree, places: &Places, drive: &Drive) -> Breakdown {
        let used = drive.total.saturating_sub(drive.free);
        let root = &tree.root;
        let size_of = |path: &Path| size_of(tree, path);
        let system: u64 = [
            "Windows",
            "Windows.old",
            "Recovery",
            "System Volume Information",
            "$WinREAgent",
            "$Recycle.Bin",
        ]
        .iter()
        .map(|n| size_of(&root.join(n)))
        .sum();
        let local_programs = size_of(&places.local.join("Programs"));
        let apps = ["Program Files", "Program Files (x86)"]
            .iter()
            .map(|n| size_of(&root.join(n)))
            .sum::<u64>()
            + local_programs;
        let app_data = (size_of(&places.profile.join("AppData")) + size_of(&places.program_data))
            .saturating_sub(local_programs);
        // Loose files in the root of the system drive are Windows' memory files (pagefile, hiberfil).
        let in_folders: u64 = tree
            .children(0)
            .iter()
            .map(|&id| tree.dirs[id as usize].size)
            .sum();
        let loose = tree.dirs[0].size.saturating_sub(in_folders);
        // Windows can keep its memory file on any drive.
        let memory: u64 = tree
            .files
            .iter()
            .filter(|f| f.dir == 0 && explain::root_file(&f.name).is_some())
            .map(|f| f.size)
            .sum();
        let loose_yours = if drive.system {
            0
        } else {
            loose.saturating_sub(memory)
        };
        let yours = (in_folders + loose_yours).saturating_sub(system + apps + app_data);
        // Folder totals can exceed the real figure because Windows links one file into many places,
        // so Windows gets whatever the other, reliable numbers leave over.
        Breakdown {
            system: used.saturating_sub(apps + app_data + yours),
            apps,
            app_data,
            yours,
        }
    }

    fn managed(&self) -> Vec<Managed> {
        let root = &self.tree.root;
        let file = |name: &str| {
            let named = self
                .tree
                .files
                .iter()
                .find(|f| f.dir == 0 && f.name.eq_ignore_ascii_case(name));
            named.map_or(0, |f| f.size)
        };
        let old = ["Windows.old", "$WINDOWS.~BT", "$Windows.~WS"]
            .iter()
            .map(|n| self.size_of(&root.join(n)))
            .sum();
        let mut list = vec![
            Managed {
                id: "previous-windows",
                title: "Previous Windows version",
                text: "Lets you go back after an upgrade. If this version works well, remove it in Settings under Temporary files.",
                size: old,
            },
            Managed {
                id: "hibernation",
                title: "Hibernation file",
                text: "Holds your open work while the laptop hibernates, and speeds up starting. Keep it unless you never hibernate.",
                size: file("hiberfil.sys"),
            },
            Managed {
                id: "page-file",
                title: "Memory overflow file",
                text: "Windows uses it when memory runs low. Windows sizes it itself; leave it alone.",
                size: file("pagefile.sys") + file("swapfile.sys"),
            },
        ];
        list.retain(|m| m.size > 0);
        list
    }

    pub fn report(&self) -> Report<'_> {
        Report {
            drive: &self.drive,
            breakdown: self.breakdown.clone(),
            groups: &self.groups,
            items: &self.items,
            projects: &self.projects,
            apps: &self.apps,
            managed: self.managed(),
            bin: recycle::bin(self.drive.letter),
            tracked: self.tracked,
            admin: sys::is_admin(),
            finished: self.finished,
            files: self.tree.dirs[0].files,
            unreadable: self.tree.unreadable,
        }
    }

    pub fn browse(&self, id: u32) -> Option<Listing> {
        let here = self.tree.dirs.get(id as usize)?;
        let explain = |id: u32| {
            let dir = &self.tree.dirs[id as usize];
            explain::folder(
                &self.tree.path(id),
                &self.places,
                dir.rebuildable,
                dir.program,
            )
        };
        let mut rows: Vec<Row> = self
            .tree
            .children(id)
            .iter()
            .map(|&child| {
                let dir = &self.tree.dirs[child as usize];
                Row {
                    dir: Some(child),
                    name: dir.name.to_string(),
                    size: dir.size,
                    files: dir.files,
                    modified: dir.modified,
                    about: explain(child),
                }
            })
            .collect();
        rows.extend(self.tree.files.iter().filter(|f| f.dir == id).map(|f| Row {
            dir: None,
            name: f.name.to_string(),
            size: f.size,
            files: 1,
            modified: f.times.modified,
            about: (id == 0).then(|| explain::root_file(&f.name)).flatten(),
        }));
        let rest = here.size.saturating_sub(rows.iter().map(|r| r.size).sum());
        if rest > 0 {
            let counted: u64 = rows.iter().map(|r| r.files).sum();
            rows.push(Row {
                dir: None,
                name: "Smaller files in this folder".into(),
                size: rest,
                files: here.files.saturating_sub(counted),
                modified: 0,
                about: None,
            });
        }
        rows.sort_by_key(|r| std::cmp::Reverse(r.size));
        let mut trail = vec![(id, here.name.to_string())];
        let mut at = id;
        while at != 0 {
            at = self.tree.dirs[at as usize].parent;
            trail.push((at, self.tree.dirs[at as usize].name.to_string()));
        }
        trail.reverse();
        Some(Listing {
            trail,
            about: explain(id),
            size: here.size,
            rows,
        })
    }

    /// Removes the chosen groups and items, then forgets them so they can't be chosen twice.
    pub fn clean(
        &mut self,
        groups: &[String],
        items: &[u32],
        tick: impl Fn(&str) + Send + Sync,
    ) -> Outcome {
        let mut out = Outcome::default();
        let chosen: Vec<&Group> = self
            .groups
            .iter()
            .filter(|g| groups.iter().any(|id| id == g.id))
            .collect();
        clean::caches(&chosen, &mut out, &tick);
        let folders: Vec<&Item> = self
            .projects
            .iter()
            .filter(|i| items.contains(&i.id))
            .collect();
        clean::projects(&folders, &self.places, &mut out, &tick);
        let picked: Vec<&Item> = self
            .items
            .iter()
            .filter(|i| items.contains(&i.id))
            .collect();
        clean::personal(&picked, &self.places, &mut out, &tick);

        self.items.retain(|i| !out.done_items.contains(&i.id));
        self.projects.retain(|i| !out.done_items.contains(&i.id));
        self.groups = rules::groups(&self.places, self.drive.letter, sys::is_admin());
        // The folder tree is from the scan, so adjust its totals instead of measuring again.
        let b = &mut self.breakdown;
        b.app_data = b.app_data.saturating_sub(out.freed - out.freed_projects);
        b.yours = b.yours.saturating_sub(out.freed_projects);
        b.yours = b.yours.saturating_sub(out.recycled);
        b.system += out.recycled;
        self.refresh_drive();
        out
    }

    /// Permanently empties this drive's Recycle Bin.
    pub fn empty_bin(&mut self) -> Result<(), String> {
        let held = recycle::bin(self.drive.letter).size;
        recycle::empty(self.drive.letter)?;
        self.breakdown.system = self.breakdown.system.saturating_sub(held);
        self.refresh_drive();
        Ok(())
    }

    /// Reads the list of programs again, after an uninstaller may have changed it.
    pub fn refresh_apps(&mut self) {
        self.apps = apps::installed(&self.tree, self.drive.letter, self.tracked);
        date_by_traces(&mut self.apps, &self.groups);
        self.refresh_drive();
    }

    fn refresh_drive(&mut self) {
        if let Some(drive) = sys::drive(self.drive.letter) {
            self.drive = drive;
        }
    }
}

/// Android Studio rewrites its index folder on every run, so that folder's date says when it last ran.
/// That beats a last-read date, which a virus scan can refresh.
fn date_by_traces(apps: &mut [App], groups: &[Group]) {
    const REWRITTEN_EVERY_RUN: &str = "android-studio";
    let Some(trace) = groups.iter().find(|g| g.id == REWRITTEN_EVERY_RUN) else {
        return;
    };
    for app in apps {
        if app.last_opened.is_none() && app.leaves.contains(&REWRITTEN_EVERY_RUN) {
            app.last_read = Some(trace.last_change);
        }
    }
}

fn size_of(tree: &Tree, path: &Path) -> u64 {
    tree.find(path).map_or(0, |id| tree.dirs[id as usize].size)
}
