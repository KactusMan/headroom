//! Plain-language answers to "what is this folder, and can I touch it?"

use std::path::Path;

use serde::Serialize;

use crate::places::{Places, parts, same};
use crate::scan::Rebuildable;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Advice {
    /// Removing it by hand can break Windows or an app.
    Leave,
    /// There is a proper way to shrink it, described in the text.
    Manage,
    /// It belongs to the person at the keyboard.
    Yours,
    /// Comes back by itself.
    Clearable,
    /// An installed program: remove it from the Programs page.
    Uninstall,
    /// Handled on the Developer page.
    Developer,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct About {
    pub advice: Advice,
    pub text: &'static str,
}

const fn about(advice: Advice, text: &'static str) -> Option<About> {
    Some(About { advice, text })
}

/// Windows' own files that sit loose at the top of the drive.
pub fn root_file(name: &str) -> Option<About> {
    use Advice::Leave;
    match name.to_lowercase().as_str() {
        "hiberfil.sys" => about(
            Leave,
            "Your open work is saved here while the laptop hibernates.",
        ),
        "pagefile.sys" | "swapfile.sys" => {
            about(Leave, "Extra room Windows uses when memory runs low.")
        }
        _ => None,
    }
}

pub fn folder(
    path: &Path,
    places: &Places,
    rebuildable: Option<Rebuildable>,
    program: bool,
) -> Option<About> {
    use Advice::*;
    if rebuildable.is_some() {
        return about(
            Developer,
            "Downloaded or built by developer tools. Clear it from the Developer page; the project can recreate it.",
        );
    }
    let names = parts(path);
    let tail: Vec<&str> = names.iter().skip(1).map(String::as_str).collect();
    if same(path, &places.profile) {
        return about(
            Yours,
            "Your account: documents, downloads, pictures, and the settings of your apps.",
        );
    }
    if same(path, &places.downloads) {
        return about(
            Yours,
            "Everything you've downloaded. Usually the best place to find things you no longer need.",
        );
    }
    if places.personal.iter().any(|p| same(p, path)) {
        return about(Yours, "Your own files. Only you can say what matters here.");
    }
    match tail.as_slice() {
        ["windows"] => about(
            Leave,
            "Windows itself. Deleting things here by hand can stop the PC from starting.",
        ),
        ["windows", "winsxs"] => about(
            Leave,
            "Parts Windows needs for updates and repairs. It looks bigger than it is, because many files are counted twice. Windows' own Storage page can trim it.",
        ),
        ["windows", "installer"] => about(
            Leave,
            "Needed to update or uninstall your apps. Deleting it breaks both.",
        ),
        ["windows", "system32" | "syswow64"] => {
            about(Leave, "The core of Windows. Never touch it.")
        }
        ["windows", "softwaredistribution"] => about(
            Manage,
            "Windows Update's working folder. Headroom clears the leftover downloads inside it.",
        ),
        ["windows", "temp"] => about(
            Clearable,
            "Windows' scratch space. Headroom clears the old files here.",
        ),
        ["windows", _, ..] => about(Leave, "Part of Windows."),
        ["windows.old"] => about(
            Manage,
            "Your previous version of Windows, kept so you can go back. Remove it from Windows' Storage page.",
        ),
        ["program files" | "program files (x86)"] => about(
            Uninstall,
            "Your installed programs. Remove the ones you don't need from the Programs page.",
        ),
        ["program files" | "program files (x86)", _, ..] => about(
            Uninstall,
            "Part of an installed app. Uninstall the app if you don't need it.",
        ),
        ["programdata"] => about(Leave, "Data apps share between everyone who uses this PC."),
        ["programdata", "package cache"] => {
            about(Leave, "Installers needed to repair or uninstall apps.")
        }
        ["programdata", _, ..] => about(Leave, "An app's shared data."),
        ["$recycle.bin"] => about(Manage, "The Recycle Bin. Empty it from the Clean up page."),
        ["system volume information"] => about(
            Leave,
            "Restore points and drive records managed by Windows.",
        ),
        ["recovery" | "$winreagent" | "boot" | "efi" | "$sysreset"] => {
            about(Leave, "Used to repair Windows when it won't start.")
        }
        ["$windows.~bt" | "$windows.~ws"] => about(
            Manage,
            "Files for a Windows upgrade. Remove them from Windows' Storage page.",
        ),
        ["users"] => about(Manage, "One folder for each person who uses this PC."),
        ["users", "public"] => about(Yours, "Files shared between everyone on this PC."),
        ["users", _] => about(Leave, "Another account on this PC."),
        ["users", _, "appdata"] => about(
            Leave,
            "Settings, sign-ins and saved data for your apps. Headroom clears only the safe parts.",
        ),
        ["users", _, "appdata", "local"] => about(Leave, "App data and caches for this PC."),
        ["users", _, "appdata", "locallow"] => about(
            Leave,
            "Data from games and browser-based apps, including saved games.",
        ),
        ["users", _, "appdata", "roaming"] => about(Leave, "App settings and sign-ins."),
        ["users", _, "appdata", "local", "temp"] => about(
            Clearable,
            "Your apps' scratch space. Headroom clears the old files here.",
        ),
        ["users", _, "appdata", "local", "programs"] => about(
            Uninstall,
            "Apps installed just for you. Uninstall them instead of deleting folders.",
        ),
        ["users", _, "appdata", "local", "packages"] => about(
            Leave,
            "Data for Microsoft Store apps, and any Linux systems you installed.",
        ),
        ["users", _, "appdata", "local", "android", ..] => about(
            Developer,
            "Android's build tools and emulator images. Remove them from the Developer page.",
        ),
        [
            "users",
            _,
            "appdata",
            "local",
            "npm-cache" | "yarn" | "pnpm" | "pip" | "uv" | "go-build" | "ms-playwright",
            ..,
        ] => about(
            Developer,
            "Packages downloaded by developer tools. Clear them from the Developer page.",
        ),
        ["users", _, "appdata", "local", "docker"] => about(
            Manage,
            "Docker's images and containers. Shrink it with \"docker system prune\".",
        ),
        ["users", _, "appdata", ..] => about(Leave, "An app's settings and data."),
        [
            "users",
            _,
            ".gradle" | ".npm" | ".nuget" | ".m2" | ".cargo" | ".rustup",
        ] => about(
            Developer,
            "Files downloaded by developer tools. Clear it from the Developer page.",
        ),
        ["users", _, ".ollama" | ".cache" | ".lmstudio"] => about(
            Manage,
            "Often downloaded AI models. Remove models from the app that fetched them.",
        ),
        ["users", _, ".android"] => about(
            Developer,
            "Android phone emulators. Remove them from the Developer page.",
        ),
        ["users", _, ".ssh" | ".gnupg"] => about(
            Leave,
            "Keys that prove who you are. Losing them locks you out of things.",
        ),
        ["users", _, n, ..] if n.starts_with('.') => about(Leave, "Settings for a developer tool."),
        ["xampp"] => about(
            Manage,
            "A local web server. Your databases and sites live inside, so uninstall it only after backing them up.",
        ),
        ["perflogs" | "intel" | "amd" | "nvidia"] => about(Leave, "Small system or driver folder."),
        _ if program => about(
            Uninstall,
            "Looks like a program. If it's listed on the Programs page, remove it there.",
        ),
        _ => None,
    }
}
