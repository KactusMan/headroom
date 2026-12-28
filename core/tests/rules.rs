//! Checks the lists themselves. A wrong path in a rule would be deleted for good, so each one is held
//! to the same limits, including any added later.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use headroom_core::explain::{self, Advice};
use headroom_core::guard;
use headroom_core::places::{Places, parts, same, within};
use headroom_core::rules::{self, close_first};

/// A profile where every folder that rules look up by listing exists.
fn laptop() -> (tempfile::TempDir, Places) {
    let dir = tempfile::Builder::new()
        .prefix("headroom-")
        .tempdir()
        .unwrap();
    let me = dir.path().join(r"Users\Sam");
    let places = Places {
        local: me.join(r"AppData\Local"),
        roaming: me.join(r"AppData\Roaming"),
        windows: dir.path().join("Windows"),
        program_data: dir.path().join("ProgramData"),
        personal: ["Desktop", "Documents", "Downloads", "Pictures"]
            .iter()
            .map(|n| me.join(n))
            .collect(),
        downloads: me.join("Downloads"),
        profile: me,
    };
    for folder in [
        r"Google\Chrome\User Data\Default",
        r"Google\AndroidStudio2025.1",
        r"Microsoft\Edge\User Data\Profile 1",
        r"Mozilla\Firefox\Profiles\abc.default",
    ] {
        fs::create_dir_all(places.local.join(folder)).unwrap();
    }
    (dir, places)
}

#[test]
fn every_rule_stays_inside_app_or_system_cache_folders() {
    let (_dir, p) = laptop();
    let rules = rules::all(&p);
    assert!(rules.len() > 25);
    for rule in &rules {
        assert!(!rule.roots.is_empty(), "{} has no folders", rule.id);
        for root in &rule.roots {
            let inside_app_data = within(root, &p.local) || within(root, &p.roaming);
            let hidden_tool = root.strip_prefix(&p.profile).is_ok_and(|rest| {
                rest.to_string_lossy().starts_with('.') || rest == Path::new(r"go\pkg\mod")
            });
            let system = within(root, &p.windows) || within(root, &p.program_data);
            assert!(
                inside_app_data || hidden_tool || system,
                "{}: {}",
                rule.id,
                root.display()
            );
            assert!(
                !system || rule.admin,
                "{} touches a system folder without saying so",
                rule.id
            );

            // Never a whole app data folder, a person's own folder, or anything holding one.
            for whole in [
                &p.local,
                &p.roaming,
                &p.windows,
                &p.program_data,
                &p.profile,
            ] {
                assert!(
                    !within(whole, root),
                    "{} covers {}",
                    rule.id,
                    whole.display()
                );
            }
            assert!(
                !p.personal
                    .iter()
                    .any(|own| within(own, root) || within(root, own)),
                "{}",
                rule.id
            );
        }
    }
}

#[test]
fn rules_never_name_places_that_hold_settings_or_sign_ins() {
    let (_dir, p) = laptop();
    let precious = [
        "cookies",
        "login data",
        "local storage",
        "indexeddb",
        "bookmarks",
        "history",
        "user",
        "sessions",
        "leveldb",
        "storage",
        "extensions",
        ".ssh",
        "keystore",
    ];
    for rule in rules::all(&p) {
        for root in &rule.roots {
            let last = parts(root).pop().unwrap();
            assert!(
                !precious.contains(&last.as_str()),
                "{}: {}",
                rule.id,
                root.display()
            );
        }
    }
}

#[test]
fn rules_are_distinct_and_explain_themselves() {
    let (_dir, p) = laptop();
    let rules = rules::all(&p);
    let ids: HashSet<_> = rules.iter().map(|r| r.id).collect();
    assert_eq!(ids.len(), rules.len(), "two rules share an id");
    let roots: Vec<(&str, &PathBuf)> = rules
        .iter()
        .flat_map(|r| r.roots.iter().map(|x| (r.id, x)))
        .collect();
    for (i, (id, root)) in roots.iter().enumerate() {
        for (other, second) in &roots[i + 1..] {
            assert!(
                !within(root, second) && !within(second, root),
                "{id} and {other} would count files twice"
            );
        }
    }
    for rule in &rules {
        for text in [rule.title, rule.what, rule.effect] {
            assert!(text.len() > 1, "{} is missing a description", rule.id);
        }
        assert!(
            rule.what.ends_with('.') && rule.effect.ends_with('.'),
            "{}",
            rule.id
        );
        for root in &rule.roots {
            let file = root.join("x.tmp");
            assert_eq!(guard::cache_file(&file, &rule.roots), Ok(()), "{}", rule.id);
        }
    }
}

#[test]
fn only_running_programs_block_a_rule() {
    const APPS: &[(&str, &str)] = &[("a.exe", "A"), ("b.exe", "B")];
    let running = HashSet::from(["b.exe".to_string(), "explorer.exe".to_string()]);
    assert_eq!(close_first(APPS, &running), ["B"]);
    assert!(close_first(APPS, &HashSet::new()).is_empty());
}

#[test]
fn a_running_app_keeps_its_cache_even_if_the_window_asks() {
    // This test program is certainly running, under its own name.
    let me = std::env::current_exe()
        .unwrap()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_lowercase();
    let blockers: &'static [(&'static str, &'static str)] =
        Box::leak(vec![(&*Box::leak(me.into_boxed_str()), "This test")].into_boxed_slice());
    let (_dir, p) = laptop();
    let cache = p.local.join(r"Thing\Cache");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("a"), "x").unwrap();
    let mut rule = rules::all(&p).remove(0);
    rule.roots = vec![cache.clone()];
    rule.min_age_days = 0;
    let group = rules::Group {
        id: "t",
        title: "Thing",
        what: "",
        effect: "",
        size: 1,
        count: 1,
        folders: rule.roots.clone(),
        needs_admin: false,
        close_first: vec![],
        developer: false,
        last_change: 0,
        files: rules::collect(&rule, headroom_core::sys::now()),
        blockers,
    };
    assert_eq!(group.files.len(), 1);
    let mut out = headroom_core::clean::Outcome::default();
    headroom_core::clean::caches(&[&group], &mut out, |_| {});
    assert!(cache.join("a").exists());
    assert_eq!(out.skipped[0].why, "Close This test first.");
}

#[test]
fn folders_get_the_right_advice() {
    let me = PathBuf::from(r"C:\Users\Sam");
    let p = Places {
        local: me.join(r"AppData\Local"),
        roaming: me.join(r"AppData\Roaming"),
        windows: r"C:\Windows".into(),
        program_data: r"C:\ProgramData".into(),
        personal: vec![me.join("Desktop"), me.join("Downloads")],
        downloads: me.join("Downloads"),
        profile: me,
    };
    let advice = |path: &str| explain::folder(Path::new(path), &p, None, false).map(|a| a.advice);
    for (path, expected) in [
        (r"C:\Windows", Advice::Leave),
        (r"c:\WINDOWS\WinSxS", Advice::Leave),
        (r"C:\Windows\Installer", Advice::Leave),
        (r"C:\Windows\Anything\Else", Advice::Leave),
        (r"C:\Program Files", Advice::Uninstall),
        (r"C:\Program Files\Android", Advice::Uninstall),
        (r"C:\Users\Sam\Downloads", Advice::Yours),
        (r"C:\Users\Sam\.ssh", Advice::Leave),
        (r"C:\Users\Sam\.android", Advice::Developer),
        (r"C:\Users\Sam\AppData\Local\Android\Sdk", Advice::Developer),
        (r"C:\Users\Sam\AppData\Local\Unknown", Advice::Leave),
        (r"C:\Users\Sam\AppData\Local\Temp", Advice::Clearable),
        (r"C:\Users\Other", Advice::Leave),
    ] {
        assert_eq!(advice(path), Some(expected), "{path}");
    }
    assert_eq!(
        advice(r"C:\Users\Sam\code"),
        None,
        "says nothing rather than guess"
    );
    assert!(same(&p.downloads, Path::new(r"c:\users\sam\DOWNLOADS\")));
}
