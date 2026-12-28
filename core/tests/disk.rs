//! These touch the real disk, always inside a fresh temporary folder.

use std::collections::HashSet;
use std::fs::{self, File, FileTimes, OpenOptions};
use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use headroom_core::clean::{Outcome, caches, personal, projects};
use headroom_core::history::{Entry, History, Method, Run};
use headroom_core::places::Places;
use headroom_core::recycle;
use headroom_core::review::{self, Confidence, Kind};
use headroom_core::rules::{CacheFile, Group, Rule, collect};
use headroom_core::scan::{Progress, Rebuildable, walk};
use headroom_core::sys;
use headroom_core::usage::Recent;

fn places(root: &Path) -> Places {
    let me = root.join("me");
    Places {
        local: me.join(r"AppData\Local"),
        roaming: me.join(r"AppData\Roaming"),
        windows: root.join("Windows"),
        program_data: root.join("ProgramData"),
        personal: vec![me.join("Desktop"), me.join("Downloads"), me.join("Videos")],
        downloads: me.join("Downloads"),
        profile: me,
    }
}

/// Writes a file whose created, changed and read dates are all `days` ago.
fn put(path: &Path, len: usize, days: u64) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![7u8; len]).unwrap();
    let when = SystemTime::now() - Duration::from_secs(days * 86_400);
    let times = FileTimes::new()
        .set_created(when)
        .set_modified(when)
        .set_accessed(when);
    OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_times(times)
        .unwrap();
}

fn rule(root: PathBuf, days: i64) -> Rule {
    Rule {
        id: "t",
        title: "Test cache",
        what: "",
        effect: "",
        roots: vec![root],
        min_age_days: days,
        prefixes: &[],
        admin: false,
        blockers: &[],
        developer: false,
    }
}

fn group(root: PathBuf, files: Vec<CacheFile>) -> Group {
    Group {
        id: "t",
        title: "Test cache",
        what: "",
        effect: "",
        size: 0,
        count: files.len(),
        folders: vec![root],
        needs_admin: false,
        close_first: vec![],
        developer: false,
        last_change: 0,
        files,
        blockers: &[],
    }
}

fn junction(link: &Path, to: &Path) {
    assert!(
        Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link)
            .arg(to)
            .output()
            .unwrap()
            .status
            .success()
    );
}

const MB: usize = 1 << 20;

#[test]
fn walk_totals_sizes_and_does_not_follow_junctions() {
    let dir = tempfile::Builder::new()
        .prefix("headroom-")
        .tempdir()
        .unwrap();
    let root = dir.path().join("root");
    put(&root.join(r"a\b\one.bin"), 1000, 1);
    put(&root.join(r"a\two.bin"), 500, 1);
    put(&dir.path().join(r"outside\huge.bin"), 9999, 1);
    junction(&root.join("link"), &dir.path().join("outside"));
    junction(&root.join(r"a\loop"), &root);

    let tree = walk(&root, &Progress::default()).unwrap();
    assert_eq!((tree.dirs[0].size, tree.dirs[0].files), (1500, 2));
    let b = tree.find(&root.join(r"A\B")).unwrap();
    assert_eq!(tree.dirs[b as usize].size, 1000);
    assert_eq!(tree.path(b), root.join(r"a\b"));
}

#[test]
fn cancelling_a_walk_returns_nothing() {
    let progress = Progress::default();
    progress
        .cancel
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(walk(&std::env::temp_dir(), &progress).is_none());
}

#[test]
fn suggests_the_forgotten_video_and_nothing_risky() {
    let dir = tempfile::Builder::new()
        .prefix("headroom-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let p = places(root);
    let big = 21 * MB;
    put(&p.profile.join(r"Videos\old.mp4"), big, 400);
    put(&p.profile.join(r"Videos\new.mp4"), big, 3);
    put(&p.profile.join(r"Videos\mystery.qqq"), big, 400);
    put(&p.profile.join(r"Downloads\setup.exe"), 2 * MB, 100);
    put(&p.profile.join(r"tools\setup.exe"), 2 * MB, 100);
    put(&p.profile.join(r"AppData\Local\App\intro.mp4"), big, 400);
    put(&p.profile.join(r"tools\game\intro.mp4"), big, 400);
    put(&p.profile.join(r"tools\game\engine.dll"), 10, 400);
    // A stray library in Downloads doesn't make Downloads a program.
    put(&p.profile.join(r"Downloads\stray.dll"), 10, 400);
    // An old project's packages can be rebuilt; an active project's are left out.
    put(&p.profile.join(r"code\old\package.json"), 10, 200);
    put(&p.profile.join(r"code\old\node_modules\x\x.js"), big, 200);
    // Not edited for ages, but built two days ago, so it's in use.
    put(&p.profile.join(r"code\running\package.json"), 10, 200);
    put(
        &p.profile.join(r"code\running\node_modules\x\x.js"),
        big,
        200,
    );
    put(&p.profile.join(r"code\running\.next\build.js"), big, 2);
    put(&p.profile.join(r"code\live\package.json"), 10, 2);
    put(&p.profile.join(r"code\live\node_modules\x\x.js"), big, 200);
    put(&p.profile.join(r"code\none\node_modules\x\x.js"), big, 200);

    let tree = walk(root, &Progress::default()).unwrap();
    assert!(
        tree.dirs
            .iter()
            .filter(|d| d.rebuildable == Some(Rebuildable::NodeModules))
            .count()
            == 3
    );
    let items = review::suggest(&tree, &p, &Recent::load(&p), true, sys::now());
    let names: HashSet<_> = items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, HashSet::from(["old.mp4", "setup.exe"]));
    // The developer page lists every project, longest unused first.
    let folders = review::projects(&tree, &p, sys::now());
    let idle: Vec<_> = folders
        .iter()
        .map(|i| (i.name.as_str(), i.usage.idle_days >= 90))
        .collect();
    assert_eq!(idle[0], ("old \u{203a} node_modules", true));
    assert!(idle[1..].iter().all(|(_, unused)| !unused), "{idle:?}");
    let setup = items.iter().find(|i| i.kind == Kind::Installer).unwrap();
    assert!(setup.path.starts_with(&p.downloads));
}

#[test]
fn collects_only_old_enough_files_and_ignores_links() {
    let dir = tempfile::Builder::new()
        .prefix("headroom-")
        .tempdir()
        .unwrap();
    let cache = dir.path().join(r"x\y\cache");
    put(&cache.join("old.tmp"), 10, 30);
    put(&cache.join("fresh.tmp"), 10, 1);
    put(&dir.path().join(r"docs\thesis.docx"), 10, 30);
    junction(&cache.join("escape"), &dir.path().join("docs"));
    let found = collect(&rule(cache.clone(), 7), sys::now());
    assert_eq!(
        found.iter().map(|f| f.path.clone()).collect::<Vec<_>>(),
        [cache.join("old.tmp")]
    );
}

#[test]
fn clearing_a_cache_keeps_what_is_open_changed_or_outside() {
    let dir = tempfile::Builder::new()
        .prefix("headroom-")
        .tempdir()
        .unwrap();
    let cache = dir.path().join(r"x\y\cache");
    for name in [r"deep\er\gone.tmp", "open.tmp", "changed.tmp"] {
        put(&cache.join(name), 100, 30);
    }
    let outside = dir.path().join("outside.txt");
    put(&outside, 100, 30);
    let mut files = collect(&rule(cache.clone(), 7), sys::now());
    assert_eq!(files.len(), 3);
    // As if a bug had slipped a foreign path into the list.
    files.push(CacheFile {
        path: outside.clone(),
        size: 100,
        arrived: 0,
        modified: files[0].modified,
    });

    let _open = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(cache.join("open.tmp"))
        .unwrap();
    fs::write(cache.join("changed.tmp"), "new content").unwrap();

    let mut out = Outcome::default();
    caches(&[&group(cache.clone(), files)], &mut out, |_| {});
    assert_eq!(out.freed, 100);
    assert!(!cache.join("deep").exists(), "emptied folders are tidied");
    assert!(
        cache.exists() && cache.join("open.tmp").exists() && cache.join("changed.tmp").exists()
    );
    assert!(outside.exists());
    assert_eq!(out.skipped.len(), 3, "{:?}", out.skipped);
}

#[test]
fn a_folder_swapped_for_a_junction_after_the_scan_is_not_followed() {
    let dir = tempfile::Builder::new()
        .prefix("headroom-")
        .tempdir()
        .unwrap();
    let cache = dir.path().join(r"x\y\cache");
    let docs = dir.path().join("docs");
    put(&cache.join(r"sub\a.txt"), 10, 30);
    put(&docs.join("a.txt"), 10, 30);
    let files = collect(&rule(cache.clone(), 7), sys::now());
    fs::remove_dir_all(cache.join("sub")).unwrap();
    junction(&cache.join("sub"), &docs);

    let mut out = Outcome::default();
    caches(&[&group(cache, files)], &mut out, |_| {});
    assert_eq!(out.freed, 0);
    assert!(docs.join("a.txt").exists());
}

#[test]
fn an_old_backup_is_never_called_unneeded() {
    let dir = tempfile::Builder::new()
        .prefix("headroom-")
        .tempdir()
        .unwrap();
    let p = places(dir.path());
    put(&p.profile.join(r"Videos\clip.zip"), 21 * MB, 400);
    put(
        &p.profile.join(r"Videos\site Backup\uploads.zip"),
        21 * MB,
        400,
    );
    let tree = walk(dir.path(), &Progress::default()).unwrap();
    let items = review::suggest(&tree, &p, &Recent::load(&p), true, sys::now());
    let sure = |name: &str| items.iter().find(|i| i.name == name).unwrap().confidence;
    assert_eq!(sure("clip.zip"), Confidence::Likely);
    assert_eq!(sure("uploads.zip"), Confidence::Check);
}

fn one_video(root: &Path) -> (Places, Vec<review::Item>, PathBuf) {
    let p = places(root);
    let video = p.profile.join(r"Videos\headroom test clip.mp4");
    put(&video, 21 * MB, 400);
    let tree = walk(root, &Progress::default()).unwrap();
    let items = review::suggest(&tree, &p, &Recent::load(&p), true, sys::now());
    assert_eq!(items.len(), 1);
    (p, items, video)
}

#[test]
fn recycles_a_file_and_puts_it_back() {
    let dir = tempfile::Builder::new()
        .prefix("headroom-")
        .tempdir()
        .unwrap();
    let (p, items, video) = one_video(dir.path());
    let mut out = Outcome::default();
    personal(&[&items[0]], &p, &mut out, |_| {});
    assert_eq!(
        (out.recycled_count, out.skipped.len()),
        (1, 0),
        "{:?}",
        out.skipped
    );
    assert!(!video.exists());

    recycle::restore(&video).unwrap();
    assert_eq!(fs::read(&video).unwrap(), vec![7u8; 21 * MB]);
    assert!(
        recycle::restore(&video).is_err(),
        "nothing left in the bin to restore"
    );
}

#[test]
fn restoring_never_overwrites() {
    let dir = tempfile::Builder::new()
        .prefix("headroom-")
        .tempdir()
        .unwrap();
    let (p, items, video) = one_video(dir.path());
    let mut out = Outcome::default();
    personal(&[&items[0]], &p, &mut out, |_| {});
    fs::write(&video, "something newer").unwrap();
    assert!(recycle::restore(&video).is_err());
    assert_eq!(fs::read(&video).unwrap(), b"something newer");
    fs::remove_file(&video).unwrap();
    recycle::restore(&video).unwrap();
}

#[test]
fn leaves_files_that_are_open_or_changed() {
    let dir = tempfile::Builder::new()
        .prefix("headroom-")
        .tempdir()
        .unwrap();
    let (p, items, video) = one_video(dir.path());
    {
        let _open = File::open(&video).unwrap();
        let mut out = Outcome::default();
        personal(&[&items[0]], &p, &mut out, |_| {});
        assert!(
            video.exists() && out.recycled_count == 0,
            "{:?}",
            out.skipped
        );
    }
    fs::write(&video, "edited since the scan").unwrap();
    let mut out = Outcome::default();
    personal(&[&items[0]], &p, &mut out, |_| {});
    assert!(video.exists() && out.recycled_count == 0);
}

#[test]
fn history_survives_a_damaged_line() {
    let dir = tempfile::Builder::new()
        .prefix("headroom-")
        .tempdir()
        .unwrap();
    let history = History::at(&dir.path().join("new"));
    let run = |path: &str, method| Run {
        when: 1,
        entries: vec![Entry {
            name: "n".into(),
            path: path.into(),
            size: 1,
            count: 1,
            method,
        }],
    };
    history.add(&run(r"C:\a.mp4", Method::Recycled)).unwrap();
    let file = dir.path().join(r"new\history.jsonl");
    let mut text = fs::read_to_string(&file).unwrap();
    text.push_str("{half a li\n");
    fs::write(&file, text).unwrap();
    history.add(&run("", Method::Deleted)).unwrap();
    assert_eq!(history.runs().len(), 2);
    assert!(history.recycled(Path::new(r"C:\a.mp4")));
    assert!(!history.recycled(Path::new(r"C:\b.mp4")));
}

fn one_project(root: &Path) -> (Places, Vec<review::Item>, PathBuf) {
    let p = places(root);
    let site = p.profile.join(r"code\site");
    put(&site.join("package.json"), 10, 200);
    put(&site.join("index.js"), 10, 200);
    put(&site.join(r"node_modules\lib\big.js"), 21 * MB, 200);
    let tree = walk(root, &Progress::default()).unwrap();
    let items = review::projects(&tree, &p, sys::now());
    assert_eq!(items.len(), 1);
    (p, items, site)
}

#[test]
fn removing_node_modules_keeps_the_project_and_linked_packages() {
    let dir = tempfile::Builder::new()
        .prefix("headroom-")
        .tempdir()
        .unwrap();
    let (p, items, site) = one_project(dir.path());
    // Package managers link local packages into node_modules; the real code must survive.
    let shared = p.profile.join(r"code\shared");
    put(&shared.join("precious.js"), 10, 200);
    junction(&site.join(r"node_modules\shared"), &shared);

    let mut out = Outcome::default();
    projects(&[&items[0]], &p, &mut out, |_| {});
    assert_eq!(out.freed, 21 * MB as u64, "{:?}", out.skipped);
    assert!(site.join("package.json").exists() && site.join("index.js").exists());
    assert!(shared.join("precious.js").exists());
    assert_eq!(
        fs::read_dir(&site).unwrap().count(),
        2,
        "nothing left behind"
    );
}

#[test]
fn node_modules_in_use_or_without_a_project_file_is_kept_whole() {
    let dir = tempfile::Builder::new()
        .prefix("headroom-")
        .tempdir()
        .unwrap();
    let (p, items, site) = one_project(dir.path());
    let lib = site.join(r"node_modules\lib\big.js");
    {
        let _running = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&lib)
            .unwrap();
        let mut out = Outcome::default();
        projects(&[&items[0]], &p, &mut out, |_| {});
        assert!(lib.exists() && out.freed == 0 && out.skipped.len() == 1);
    }
    fs::remove_file(site.join("package.json")).unwrap();
    let mut out = Outcome::default();
    projects(&[&items[0]], &p, &mut out, |_| {});
    assert!(lib.exists() && out.freed == 0);
}

#[test]
fn every_kind_of_project_folder_needs_the_file_that_rebuilds_it() {
    let dir = tempfile::Builder::new()
        .prefix("headroom-")
        .tempdir()
        .unwrap();
    let p = places(dir.path());
    let code = p.profile.join("code");
    let big = 6 * MB;
    let kinds: &[(&str, &[&str], &str, &[&str])] = &[
        ("next", &["package.json"], ".next", &[]),
        ("rust", &["Cargo.toml"], "target", &["CACHEDIR.TAG"]),
        ("python", &["requirements.txt"], ".venv", &["pyvenv.cfg"]),
        ("uv", &["pyproject.toml"], "env", &["pyvenv.cfg"]),
        ("android", &["build.gradle.kts"], "build", &[]),
        ("php", &["composer.lock"], "vendor", &[]),
    ];
    for (name, beside, folder, inside) in kinds {
        for file in *beside {
            put(&code.join(name).join(file), 10, 200);
        }
        for project in [name.to_string(), format!("{name}-bare")] {
            put(&code.join(&project).join(folder).join("big.bin"), big, 200);
            for file in *inside {
                put(&code.join(&project).join(folder).join(file), 10, 200);
            }
        }
    }
    let tree = walk(dir.path(), &Progress::default()).unwrap();
    let items = review::projects(&tree, &p, sys::now());
    let found: HashSet<_> = items.iter().map(|i| i.name.clone()).collect();
    let expected = kinds
        .iter()
        .map(|(name, _, folder, _)| format!("{name} \u{203a} {folder}"))
        .collect();
    assert_eq!(
        found, expected,
        "a folder without its project file is never offered"
    );

    let mut out = Outcome::default();
    projects(&items.iter().collect::<Vec<_>>(), &p, &mut out, |_| {});
    assert_eq!(
        (out.done_items.len(), out.skipped.len()),
        (kinds.len(), 0),
        "{:?}",
        out.skipped
    );
    for (name, beside, folder, _) in kinds {
        assert!(
            !code.join(name).join(folder).exists() && code.join(name).join(beside[0]).exists(),
            "{name}"
        );
        assert!(
            code.join(format!("{name}-bare")).join(folder).exists(),
            "{name}"
        );
    }
}
