//! Installed apps, how big they are, and when they were last opened.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::places::{drive_letter, parts, verbatim, within};
use crate::scan::Tree;
use crate::sys::{Key, from_filetime, unix};

#[derive(Clone, Debug, Serialize)]
pub struct App {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub size: u64,
    pub last_opened: Option<i64>,
    /// When Windows has no launch on record: the last time anything read one of its programs.
    /// A recent date may be a virus scan, but an old one proves nobody has started it since.
    pub last_read: Option<i64>,
    #[serde(skip)]
    pub home: Option<PathBuf>,
    /// Runtimes and drivers: other apps may need them even though nobody opens them.
    pub support: bool,
    pub removable: bool,
    /// Rules that cover what the program leaves behind in other folders.
    pub leaves: Vec<&'static str>,
    #[serde(skip)]
    command: Option<(String, String)>,
}

const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL_32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

pub fn rot13(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char,
            'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char,
            _ => c,
        })
        .collect()
}

/// Windows' own tally of programs started from the shell, with the last time for each.
fn launches() -> HashMap<PathBuf, i64> {
    const KNOWN: &[(&str, &str)] = &[
        (
            "{6D809377-6AF0-444B-8957-A3773F02200E}",
            r"C:\Program Files",
        ),
        (
            "{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}",
            r"C:\Program Files (x86)",
        ),
        ("{F38BF404-1D43-42F2-9305-67DE0B28FC23}", r"C:\Windows"),
        (
            "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}",
            r"C:\Windows\System32",
        ),
    ];
    let mut found = HashMap::new();
    for list in [
        "{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}",
        "{F4E57C4B-2036-45F0-A9AB-443BCFE33D9F}",
    ] {
        let path =
            format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{list}\Count");
        let Some(key) = Key::user(&path) else {
            continue;
        };
        for name in key.value_names() {
            let when = key
                .bytes(&name)
                .and_then(|b| Some(u64::from_le_bytes(b.get(60..68)?.try_into().ok()?)))
                .and_then(from_filetime);
            let Some(when) = when else { continue };
            let mut target = rot13(&name);
            for (guid, folder) in KNOWN {
                target = target.replace(guid, folder);
            }
            let slot = found.entry(PathBuf::from(target)).or_insert(when);
            *slot = when.max(*slot);
        }
    }
    found
}

fn is_support(name: &str) -> bool {
    let name = name.to_lowercase();
    // Windows depends on Edge and normally refuses to remove it.
    name == "microsoft edge"
        || [
            "redistributable",
            "runtime",
            "driver",
            "sdk",
            ".net",
            "webview2",
            "chipset",
            "c++",
            "targeting pack",
            "update for",
            "host fx",
            "maintenance service",
            "health tools",
            "compatibility fix",
            "extensibility",
        ]
        .iter()
        .any(|w| name.contains(w))
}

/// The name of a Start menu or desktop shortcut. Windows also logs bare ids such as
/// `Microsoft.Windows.Explorer`, which must not match every app called "Microsoft …".
fn shortcut_name(path: &Path) -> Option<String> {
    path.extension().filter(|e| e.eq_ignore_ascii_case("lnk"))?;
    Some(path.file_stem()?.to_string_lossy().to_lowercase()).filter(|s| s != "microsoft")
}

/// Lets the id `Microsoft.VisualStudioCode` match "Microsoft Visual Studio Code".
fn letters(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn launched(
    name: &str,
    folder: Option<&Path>,
    icon: Option<&Path>,
    launches: &HashMap<PathBuf, i64>,
) -> Option<i64> {
    let name = name.to_lowercase();
    launches
        .iter()
        .filter(|(path, _)| {
            folder.is_some_and(|f| parts(f).len() > 2 && within(path, f))
                || icon.is_some_and(|i| parts(i) == parts(path))
                || letters(&path.to_string_lossy())
                    == letters(name.split(" (").next().unwrap_or(&name))
                || shortcut_name(path).is_some_and(|s| {
                    s == name || s.len() >= 4 && name.starts_with(&format!("{s} "))
                })
        })
        .map(|(_, when)| *when)
        .max()
}

/// Splits a registry uninstall command into program and arguments.
/// Paths are often left unquoted even with spaces in them, so the `.exe` marks the end.
pub fn split_command(command: &str) -> Option<(String, String)> {
    let command = command.trim();
    let (exe, args) = if let Some(rest) = command.strip_prefix('"') {
        rest.split_once('"')?
    } else {
        let end = command.to_ascii_lowercase().find(".exe")? + 4;
        command.split_at(end)
    };
    let args = args.trim();
    if Path::new(exe).file_stem()?.eq_ignore_ascii_case("msiexec") {
        // Some installers register "change" (/I) here; /X always means uninstall.
        let (start, end) = (args.find('{')?, args.find('}')?);
        let code = args.get(start..=end).filter(|c| c.len() > 2)?;
        return Some(("msiexec.exe".into(), format!("/X{code}")));
    }
    Some((exe.into(), args.into()))
}

/// The program's own folder, worked out from its uninstaller when Windows wasn't told.
fn home(
    folder: Option<PathBuf>,
    icon: Option<&Path>,
    command: Option<&(String, String)>,
) -> Option<PathBuf> {
    let own = |p: &Path| {
        let names = parts(p);
        let shared = [
            "package cache",
            "windows",
            "installer",
            "common files",
            "microsoft onedrive",
        ];
        names.len() > 1
            && !names.iter().any(|n| shared.contains(&n.as_str()))
            && !(names.len() == 2 && names[1].starts_with("program"))
    };
    let from_exe = |exe: &Path| {
        let mut dir = exe.parent()?;
        if dir
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("uninstall"))
        {
            dir = dir.parent()?;
        }
        own(dir).then(|| dir.to_path_buf())
    };
    folder
        .filter(|f| own(f))
        .or_else(|| command.and_then(|(exe, _)| from_exe(Path::new(exe))))
        .or_else(|| icon.and_then(from_exe))
}

/// Tools started by typing their name, which Windows never records as opened.
fn typed(name: &str) -> bool {
    let name = name.to_lowercase();
    [
        "node.js",
        "git",
        "go programming",
        "python",
        "ruby",
        "php",
        "cmake",
        "rust",
    ]
    .iter()
    .any(|t| name == *t || name.starts_with(&format!("{t} ")))
        || name.ends_with(" cli")
}

/// The latest read or arrival among a program's own `.exe` files.
fn last_read(tree: &Tree, home: &Path) -> Option<i64> {
    let top = tree.find(home)?;
    tree.files
        .iter()
        .filter(|f| f.name.to_ascii_lowercase().ends_with(".exe") && tree.inside(f.dir, top))
        .filter_map(|f| {
            let meta = std::fs::metadata(verbatim(&tree.path(f.dir).join(&*f.name))).ok()?;
            [meta.accessed(), meta.modified(), meta.created()]
                .into_iter()
                .flatten()
                .map(unix)
                .max()
        })
        .max()
}

fn leaves(name: &str) -> Vec<&'static str> {
    let name = name.to_lowercase();
    if name.starts_with("android studio") {
        vec![
            "android-sdk",
            "android-emulators",
            "android-studio",
            "gradle",
        ]
    } else if name.starts_with("node.js") {
        vec!["npm"]
    } else if name.starts_with("go programming") {
        vec!["go"]
    } else if name.starts_with("python 3") {
        vec!["python"]
    } else {
        Vec::new()
    }
}

/// Opens the program's own uninstaller, which asks its own questions.
pub fn uninstall(app: &App) -> Result<(), String> {
    let (exe, args) = app
        .command
        .as_ref()
        .ok_or("This program didn't register an uninstaller.")?;
    let known = exe == "msiexec.exe" || Path::new(exe).is_absolute() && Path::new(exe).is_file();
    if app.support || !known {
        return Err("Its uninstaller is missing. Try Windows Settings instead.".into());
    }
    if crate::sys::shell_open("open", exe, args) {
        Ok(())
    } else {
        Err("The uninstaller didn't start.".into())
    }
}

/// Apps on this drive, largest first.
pub fn installed(tree: &Tree, letter: char, tracked: bool) -> Vec<App> {
    let launches = launches();
    let mut apps: Vec<App> = Vec::new();
    let sources = [
        Key::machine(UNINSTALL),
        Key::machine(UNINSTALL_32),
        Key::user(UNINSTALL),
    ];
    for source in sources.into_iter().flatten() {
        for id in source.subkeys() {
            let Some(key) = source.sub(&id) else { continue };
            let Some(name) = key.text("DisplayName") else {
                continue;
            };
            if key.number("SystemComponent") == Some(1) || key.text("ParentKeyName").is_some() {
                continue;
            }
            let tidy = |t: String| {
                // Icons are written as `"C:\App\app.exe",0`.
                let path = t
                    .rsplit_once(',')
                    .filter(|(_, n)| n.trim().parse::<i32>().is_ok())
                    .map_or(&*t, |(p, _)| p);
                PathBuf::from(path.trim().trim_matches('"'))
            };
            let command = key.text("UninstallString").and_then(|c| split_command(&c));
            let folder = key.text("InstallLocation").map(tidy);
            let icon = key.text("DisplayIcon").map(tidy);
            let folder = home(folder, icon.as_deref(), command.as_ref());
            // Without a location Windows doesn't say which drive; nearly always it's the system one.
            let on = folder
                .as_deref()
                .or(icon.as_deref())
                .and_then(drive_letter)
                .unwrap_or('C');
            if on != letter || apps.iter().any(|a| a.name == name) {
                continue;
            }
            let measured = folder
                .as_deref()
                .filter(|f| parts(f).len() > 1)
                .and_then(|f| tree.find(f))
                .map(|id| tree.dirs[id as usize].size)
                .filter(|&size| size > 0);
            let claimed = u64::from(key.number("EstimatedSize").unwrap_or(0)) << 10;
            let last_opened = if typed(&name) {
                None
            } else {
                launched(&name, folder.as_deref(), icon.as_deref(), &launches)
            };
            apps.push(App {
                size: measured.unwrap_or(claimed),
                last_opened,
                last_read: folder
                    .as_deref()
                    .filter(|_| tracked && last_opened.is_none())
                    .and_then(|f| last_read(tree, f)),
                home: folder,
                support: is_support(&name),
                removable: command.is_some() && !is_support(&name),
                leaves: leaves(&name),
                command,
                id,
                publisher: key.text("Publisher").unwrap_or_default(),
                name,
            });
        }
    }
    apps.sort_by_key(|a| std::cmp::Reverse(a.size));
    apps
}
