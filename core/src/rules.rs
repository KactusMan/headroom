//! Places that only hold leftovers which Windows or an app rebuilds by itself.
//!
//! The bar for a rule here is high: if deleting it could lose work, settings, sign-ins or history,
//! it does not belong in this file.

use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::places::{Places, drive_letter, verbatim};
use crate::sys;

pub struct Rule {
    pub id: &'static str,
    pub title: &'static str,
    pub what: &'static str,
    pub effect: &'static str,
    pub roots: Vec<PathBuf>,
    /// Only files untouched for this long, so nothing in active use is caught.
    pub min_age_days: i64,
    /// When set, only files whose names begin with one of these.
    pub prefixes: &'static [&'static str],
    pub admin: bool,
    /// Programs that must be closed first: executable name and friendly name.
    pub blockers: &'static [(&'static str, &'static str)],
    /// Belongs on the Developer page: safe to lose, but slow to download again, so never pre-selected.
    pub developer: bool,
}

#[derive(Clone, Debug)]
pub struct CacheFile {
    pub path: PathBuf,
    pub size: u64,
    pub modified: i64,
    /// The later of created and modified.
    pub arrived: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Group {
    pub id: &'static str,
    pub title: &'static str,
    pub what: &'static str,
    pub effect: &'static str,
    pub size: u64,
    pub count: usize,
    pub folders: Vec<PathBuf>,
    pub needs_admin: bool,
    pub close_first: Vec<&'static str>,
    pub developer: bool,
    /// When anything in it last arrived or changed.
    pub last_change: i64,
    #[serde(skip)]
    pub files: Vec<CacheFile>,
    #[serde(skip)]
    pub blockers: &'static [(&'static str, &'static str)],
}

const CHROME: &[(&str, &str)] = &[("chrome.exe", "Chrome")];
const EDGE: &[(&str, &str)] = &[("msedge.exe", "Edge")];
const BRAVE: &[(&str, &str)] = &[("brave.exe", "Brave")];
const FIREFOX: &[(&str, &str)] = &[("firefox.exe", "Firefox")];
const DISCORD: &[(&str, &str)] = &[("discord.exe", "Discord")];
const SLACK: &[(&str, &str)] = &[("slack.exe", "Slack")];
const SPOTIFY: &[(&str, &str)] = &[("spotify.exe", "Spotify")];
const CODE: &[(&str, &str)] = &[("code.exe", "VS Code")];
const CURSOR: &[(&str, &str)] = &[("cursor.exe", "Cursor")];

const ANDROID: &[(&str, &str)] = &[
    ("studio64.exe", "Android Studio"),
    ("qemu-system-x86_64.exe", "the Android emulator"),
    ("adb.exe", "adb"),
];

const WEB_WHAT: &str =
    "Copies of pictures and pages from sites you've visited, kept so they load faster next time.";
const WEB_EFFECT: &str = "Sites load a little slower the first time. You stay signed in; history, bookmarks and passwords aren't touched.";

fn children(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect()
}

/// Cache folders for every profile of a Chromium-based browser.
fn chromium(user_data: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for profile in children(user_data) {
        for cache in ["Cache", "Code Cache", "GPUCache"] {
            roots.push(profile.join(cache));
        }
    }
    roots.extend(["ShaderCache", "GrShaderCache"].map(|c| user_data.join(c)));
    roots
}

fn electron(app: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    ["Cache", "Code Cache", "GPUCache"]
        .map(|c| app.join(c))
        .into_iter()
}

fn editor(app: &Path) -> Vec<PathBuf> {
    electron(app)
        .chain([app.join("CachedData"), app.join("CachedExtensionVSIXs")])
        .collect()
}

pub fn all(p: &Places) -> Vec<Rule> {
    let base = Rule {
        id: "",
        title: "",
        what: "",
        effect: "",
        roots: Vec::new(),
        min_age_days: 0,
        prefixes: &[],
        admin: false,
        blockers: &[],
        developer: false,
    };
    vec![
        Rule {
            id: "temp",
            title: "Temporary files",
            what: "Scratch files that apps and installers made while working and didn't tidy up.",
            effect: "Nothing you'll notice. Only files untouched for a week are included, so running installs are safe.",
            roots: vec![p.local.join("Temp")],
            min_age_days: 7,
            ..base
        },
        Rule {
            id: "windows-temp",
            title: "Windows temporary files",
            what: "The same kind of scratch files, made by Windows itself.",
            effect: "Nothing you'll notice.",
            roots: vec![p.windows.join("Temp")],
            min_age_days: 7,
            admin: true,
            ..base
        },
        Rule {
            id: "update-downloads",
            title: "Windows Update downloads",
            what: "Update installers left behind after the updates were installed.",
            effect: "Installed updates stay installed. Windows downloads a file again if it ever needs it.",
            roots: vec![p.windows.join(r"SoftwareDistribution\Download")],
            min_age_days: 14,
            admin: true,
            ..base
        },
        Rule {
            id: "chrome",
            title: "Chrome cache",
            what: WEB_WHAT,
            effect: WEB_EFFECT,
            roots: chromium(&p.local.join(r"Google\Chrome\User Data")),
            blockers: CHROME,
            ..base
        },
        Rule {
            id: "edge",
            title: "Edge cache",
            what: WEB_WHAT,
            effect: WEB_EFFECT,
            roots: chromium(&p.local.join(r"Microsoft\Edge\User Data")),
            blockers: EDGE,
            ..base
        },
        Rule {
            id: "brave",
            title: "Brave cache",
            what: WEB_WHAT,
            effect: WEB_EFFECT,
            roots: chromium(&p.local.join(r"BraveSoftware\Brave-Browser\User Data")),
            blockers: BRAVE,
            ..base
        },
        Rule {
            id: "firefox",
            title: "Firefox cache",
            what: WEB_WHAT,
            effect: WEB_EFFECT,
            roots: children(&p.local.join(r"Mozilla\Firefox\Profiles"))
                .iter()
                .map(|x| x.join("cache2"))
                .collect(),
            blockers: FIREFOX,
            ..base
        },
        Rule {
            id: "discord",
            title: "Discord cache",
            what: "Images, avatars and files Discord already showed you.",
            effect: "They're fetched again when needed. Your messages live online and you stay signed in.",
            roots: electron(&p.roaming.join("discord")).collect(),
            blockers: DISCORD,
            ..base
        },
        Rule {
            id: "slack",
            title: "Slack cache",
            what: "Images, avatars and files Slack already showed you.",
            effect: "They're fetched again when needed. Your messages live online and you stay signed in.",
            roots: electron(&p.roaming.join("slack")).collect(),
            blockers: SLACK,
            ..base
        },
        Rule {
            id: "spotify",
            title: "Spotify cache",
            what: "Songs you streamed, kept so they don't have to be fetched twice.",
            effect: "Songs stream again when you play them. Playlists live online, and songs saved for offline aren't touched.",
            roots: vec![p.local.join(r"Spotify\Data")],
            blockers: SPOTIFY,
            ..base
        },
        Rule {
            id: "vscode",
            title: "VS Code cache",
            what: "Compiled copies of the editor's own code, plus extension installers it has already used.",
            effect: "The editor starts slower once. Settings, extensions and unsaved work aren't touched.",
            roots: editor(&p.roaming.join("Code")),
            blockers: CODE,
            ..base
        },
        Rule {
            id: "cursor",
            title: "Cursor cache",
            what: "Compiled copies of the editor's own code, plus extension installers it has already used.",
            effect: "The editor starts slower once. Settings, extensions and unsaved work aren't touched.",
            roots: editor(&p.roaming.join("Cursor")),
            blockers: CURSOR,
            ..base
        },
        Rule {
            id: "android-sdk",
            title: "Android SDK",
            what: "Build tools, Android versions and emulator images that Android Studio downloaded.",
            effect: "You can't build Android apps, React Native and Flutter included, until you download it again from Android Studio's SDK Manager.",
            roots: vec![p.local.join(r"Android\Sdk")],
            min_age_days: 0,
            blockers: ANDROID,
            developer: true,
            ..base
        },
        Rule {
            id: "android-emulators",
            title: "Android virtual phones",
            what: "The pretend phones you made for testing apps. Each one can take several gigabytes.",
            effect: "The virtual phones and everything inside them are gone. You can create new ones in Android Studio.",
            roots: vec![p.profile.join(r".android\avd")],
            min_age_days: 0,
            blockers: ANDROID,
            developer: true,
            ..base
        },
        Rule {
            id: "android-studio",
            title: "Android Studio indexes",
            what: "Search indexes and caches Android Studio keeps for the projects you opened in it.",
            effect: "Android Studio rebuilds them. Its Local History, the undo list for old edits, is lost.",
            roots: children(&p.local.join("Google"))
                .into_iter()
                .filter(|f| {
                    f.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("AndroidStudio"))
                })
                .collect(),
            min_age_days: 0,
            blockers: ANDROID,
            developer: true,
            ..base
        },
        Rule {
            id: "gradle",
            title: "Gradle",
            what: "Libraries and build tools downloaded for Android and Java projects.",
            effect: "The next install downloads what it needs, so it takes longer and needs internet. Your projects keep working.",
            roots: vec![
                p.profile.join(r".gradle\caches"),
                p.profile.join(r".gradle\wrapper\dists"),
            ],
            min_age_days: 0,
            blockers: ANDROID,
            developer: true,
            ..base
        },
        Rule {
            id: "npm",
            title: "npm",
            what: "Every package npm has ever downloaded, kept in case it's needed again.",
            effect: "The next install downloads what it needs, so it takes longer and needs internet. Your projects keep working.",
            roots: vec![
                p.local.join(r"npm-cache\_cacache"),
                p.local.join(r"npm-cache\_npx"),
            ],
            min_age_days: 1,
            blockers: &[],
            developer: true,
            ..base
        },
        Rule {
            id: "yarn",
            title: "Yarn",
            what: "Every package Yarn has downloaded.",
            effect: "The next install downloads what it needs, so it takes longer and needs internet. Your projects keep working.",
            roots: vec![
                p.local.join(r"Yarn\Cache"),
                p.local.join(r"Yarn\Berry\cache"),
            ],
            min_age_days: 1,
            blockers: &[],
            developer: true,
            ..base
        },
        Rule {
            id: "pnpm",
            title: "pnpm store",
            what: "pnpm's shared copy of every package. Space only comes back for packages no project still uses.",
            effect: "The next install downloads what it needs, so it takes longer and needs internet. Your projects keep working.",
            roots: vec![p.local.join(r"pnpm\store")],
            min_age_days: 1,
            blockers: &[],
            developer: true,
            ..base
        },
        Rule {
            id: "bun",
            title: "Bun",
            what: "Every package Bun has downloaded.",
            effect: "The next install downloads what it needs, so it takes longer and needs internet. Your projects keep working.",
            roots: vec![p.profile.join(r".bun\install\cache")],
            min_age_days: 1,
            blockers: &[],
            developer: true,
            ..base
        },
        Rule {
            id: "python",
            title: "Python packages",
            what: "Downloads kept by pip and uv.",
            effect: "The next install downloads what it needs, so it takes longer and needs internet. Your projects keep working.",
            roots: vec![p.local.join(r"pip\cache"), p.local.join(r"uv\cache")],
            min_age_days: 1,
            blockers: &[],
            developer: true,
            ..base
        },
        Rule {
            id: "go",
            title: "Go",
            what: "Compiled pieces and modules downloaded for Go projects.",
            effect: "The next build downloads and compiles them again.",
            roots: vec![p.local.join("go-build"), p.profile.join(r"go\pkg\mod")],
            min_age_days: 1,
            blockers: &[],
            developer: true,
            ..base
        },
        Rule {
            id: "cargo",
            title: "Rust crates",
            what: "Libraries Cargo downloaded for Rust projects.",
            effect: "The next build downloads them again.",
            roots: vec![p.profile.join(r".cargo\registry")],
            min_age_days: 1,
            blockers: &[],
            developer: true,
            ..base
        },
        Rule {
            id: "nuget",
            title: "NuGet",
            what: "Libraries downloaded for .NET projects.",
            effect: "The next build downloads them again.",
            roots: vec![p.profile.join(r".nuget\packages")],
            min_age_days: 1,
            blockers: &[],
            developer: true,
            ..base
        },
        Rule {
            id: "composer",
            title: "Composer",
            what: "Packages downloaded for PHP projects.",
            effect: "The next install downloads what it needs, so it takes longer and needs internet. Your projects keep working.",
            roots: vec![
                p.local.join(r"Composer\files"),
                p.local.join(r"Composer\repo"),
            ],
            min_age_days: 1,
            blockers: &[],
            developer: true,
            ..base
        },
        Rule {
            id: "test-browsers",
            title: "Test browsers",
            what: "Whole copies of Chrome, Firefox and WebKit that Playwright and Puppeteer downloaded for automated tests.",
            effect: "Browser tests stop working until you run \"npx playwright install\" or reinstall Puppeteer.",
            roots: vec![
                p.local.join("ms-playwright"),
                p.profile.join(r".cache\puppeteer"),
            ],
            min_age_days: 0,
            blockers: &[],
            developer: true,
            ..base
        },
        Rule {
            id: "ai-models",
            title: "Hugging Face models",
            what: "AI models downloaded by Python libraries.",
            effect: "They download again the next time a script asks for them, which can take a long time.",
            roots: vec![p.profile.join(r".cache\huggingface\hub")],
            min_age_days: 0,
            blockers: &[],
            developer: true,
            ..base
        },
        Rule {
            id: "graphics",
            title: "Graphics shader cache",
            what: "Pre-computed graphics instructions made by games and your graphics driver.",
            effect: "Rebuilt automatically. A game may stutter briefly the first time you play it.",
            roots: vec![
                p.local.join("D3DSCache"),
                p.local.join(r"NVIDIA\DXCache"),
                p.local.join(r"NVIDIA\GLCache"),
                p.local.join(r"AMD\DxCache"),
            ],
            min_age_days: 1,
            ..base
        },
        Rule {
            id: "thumbnails",
            title: "Picture previews",
            what: "The small previews File Explorer shows for photos and videos. Not the photos themselves.",
            effect: "Previews are redrawn as you open folders.",
            roots: vec![p.local.join(r"Microsoft\Windows\Explorer")],
            prefixes: &["thumbcache_", "iconcache_"],
            ..base
        },
        Rule {
            id: "crash-reports",
            title: "Crash reports",
            what: "Snapshots of memory saved when an app crashed, meant for its developers.",
            effect: "Nothing, unless you're working with someone to diagnose a crash.",
            roots: vec![
                p.local.join("CrashDumps"),
                p.local.join(r"Microsoft\Windows\WER\ReportArchive"),
                p.local.join(r"Microsoft\Windows\WER\ReportQueue"),
            ],
            min_age_days: 3,
            ..base
        },
        Rule {
            id: "system-crash-reports",
            title: "Windows crash reports",
            what: "The same kind of snapshots, saved after a blue screen or a Windows service crash.",
            effect: "Nothing, unless you're diagnosing a blue screen.",
            roots: vec![
                p.windows.join("Minidump"),
                p.windows.join("LiveKernelReports"),
                p.program_data.join(r"Microsoft\Windows\WER\ReportArchive"),
                p.program_data.join(r"Microsoft\Windows\WER\ReportQueue"),
            ],
            min_age_days: 7,
            admin: true,
            ..base
        },
    ]
}

/// Lists what a rule would remove right now. Never follows links out of the cache folder.
pub fn collect(rule: &Rule, now: i64) -> Vec<CacheFile> {
    let cutoff = now - rule.min_age_days * 86_400;
    let mut found = Vec::new();
    let mut stack: Vec<PathBuf> = rule
        .roots
        .iter()
        .filter(|r| std::fs::symlink_metadata(r).is_ok_and(|m| m.is_dir()))
        .cloned()
        .collect();
    while let Some(folder) = stack.pop() {
        for entry in std::fs::read_dir(verbatim(&folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let (Ok(kind), Ok(meta)) = (entry.file_type(), entry.metadata()) else {
                continue;
            };
            let path = folder.join(entry.file_name());
            if kind.is_dir() {
                stack.push(path);
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if !rule.prefixes.is_empty() && !rule.prefixes.iter().any(|p| name.starts_with(p)) {
                continue;
            }
            let time = |t: std::io::Result<std::time::SystemTime>| t.map(sys::unix).unwrap_or(now);
            let modified = time(meta.modified());
            // Unpacked files keep old dates, so when they arrived and were last read count too.
            let arrived = modified.max(time(meta.created()));
            let touched = arrived.max(time(meta.accessed()));
            if rule.min_age_days > 0 && touched > cutoff {
                continue;
            }
            found.push(CacheFile {
                size: sys::size_on_disk(&path, meta.len(), meta.file_attributes()),
                path,
                modified,
                arrived,
            });
        }
    }
    found
}

pub fn groups(places: &Places, letter: char, admin: bool) -> Vec<Group> {
    let now = sys::now();
    let running = sys::running();
    let mut groups: Vec<Group> = all(places)
        .into_iter()
        .filter_map(|mut rule| {
            rule.roots
                .retain(|r| drive_letter(r) == Some(letter) && r.is_dir());
            let files = collect(&rule, now);
            (!files.is_empty()).then(|| Group {
                id: rule.id,
                title: rule.title,
                what: rule.what,
                effect: rule.effect,
                size: files.iter().map(|f| f.size).sum(),
                count: files.len(),
                needs_admin: rule.admin && !admin,
                close_first: close_first(rule.blockers, &running),
                developer: rule.developer,
                last_change: files.iter().map(|f| f.arrived).max().unwrap_or(0),
                folders: rule.roots,
                files,
                blockers: rule.blockers,
            })
        })
        .collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g.size));
    groups
}

/// Friendly names of the running programs that must be closed before a rule can act.
pub fn close_first(
    blockers: &'static [(&'static str, &'static str)],
    running: &std::collections::HashSet<String>,
) -> Vec<&'static str> {
    blockers
        .iter()
        .filter(|(exe, _)| running.contains(*exe))
        .map(|(_, name)| *name)
        .collect()
}
