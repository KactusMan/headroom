#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! The desktop window. It is deliberately thin: the page asks for things by number, and this file
//! looks the number up in the last scan. No command accepts a path to delete.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use headroom_core::clean::Outcome;
use headroom_core::history::{History, Run};
use headroom_core::places::Places;
use headroom_core::recycle;
use headroom_core::scan::Progress;
use headroom_core::session::{Listing, Session};
use headroom_core::sys::{self, Drive};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State};

const RESTARTED: &str = "--restarted";

struct App {
    session: Mutex<Option<Session>>,
    progress: Mutex<Arc<Progress>>,
    /// Scanning, clearing and emptying must never overlap.
    busy: AtomicBool,
    history: History,
}

type Shared<'a> = State<'a, Arc<App>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Busy<'a>(&'a AtomicBool);

impl<'a> Busy<'a> {
    fn start(flag: &'a AtomicBool) -> Result<Self, String> {
        if flag.swap(true, Relaxed) {
            return Err("Headroom is still finishing something else.".into());
        }
        Ok(Self(flag))
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Relaxed);
    }
}

impl App {
    fn with<T>(&self, f: impl FnOnce(&mut Session) -> T) -> Result<T, String> {
        lock(&self.session)
            .as_mut()
            .map(f)
            .ok_or_else(|| "Scan a drive first.".into())
    }
}

/// Runs slow work off the window's thread so the interface stays responsive.
async fn background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
struct Status {
    drives: Vec<Drive>,
    admin: bool,
}

#[tauri::command(async)]
fn status() -> Status {
    Status {
        drives: sys::drives(),
        admin: sys::is_admin(),
    }
}

/// Resolves to `false` if the scan was cancelled.
#[tauri::command]
async fn scan(app: AppHandle, state: Shared<'_>, letter: char) -> Result<bool, String> {
    let state = state.inner().clone();
    background(move || {
        let _busy = Busy::start(&state.busy)?;
        let drive = sys::drive(letter).ok_or("That drive isn't available.")?;
        let progress = Arc::new(Progress::default());
        *lock(&state.progress) = progress.clone();
        let finished = AtomicBool::new(false);
        let session = std::thread::scope(|scope| {
            scope.spawn(|| {
                while !finished.load(Relaxed) {
                    let _ = app.emit(
                        "scan-progress",
                        json!({
                            "files": progress.files.load(Relaxed),
                            "bytes": progress.bytes.load(Relaxed),
                            "used": drive.total - drive.free,
                            "current": *lock(&progress.current),
                        }),
                    );
                    std::thread::sleep(Duration::from_millis(120));
                }
            });
            let session = Session::scan(letter, Places::detect(), &progress);
            finished.store(true, Relaxed);
            session
        });
        let done = session.is_some();
        if done {
            *lock(&state.session) = session;
        }
        Ok(done)
    })
    .await
}

#[tauri::command]
fn cancel_scan(state: Shared<'_>) {
    lock(&state.progress).cancel.store(true, Relaxed);
}

#[tauri::command(async)]
fn report(state: Shared<'_>) -> Result<Value, String> {
    state.with(|s| serde_json::to_value(s.report()).map_err(|e| e.to_string()))?
}

#[tauri::command(async)]
fn browse(state: Shared<'_>, dir: u32) -> Result<Listing, String> {
    state
        .with(|s| s.browse(dir))?
        .ok_or_else(|| "That folder isn't in the last scan.".into())
}

fn item_path(state: &App, id: u32) -> Result<PathBuf, String> {
    state
        .with(|s| {
            s.items
                .iter()
                .chain(&s.projects)
                .find(|i| i.id == id)
                .map(|i| i.path.clone())
        })?
        .ok_or_else(|| "That item isn't in the last scan.".into())
}

/// Programs that have the item open at this moment.
#[tauri::command(async)]
fn open_in(state: Shared<'_>, id: u32) -> Result<Vec<String>, String> {
    let path = item_path(&state, id)?;
    Ok(if path.is_file() {
        sys::open_in(&path)
    } else {
        Vec::new()
    })
}

#[tauri::command]
async fn clean(
    app: AppHandle,
    state: Shared<'_>,
    groups: Vec<String>,
    items: Vec<u32>,
) -> Result<Outcome, String> {
    let state = state.inner().clone();
    background(move || {
        let _busy = Busy::start(&state.busy)?;
        let outcome = state.with(|s| {
            s.clean(&groups, &items, |name| {
                let _ = app.emit("clean-progress", name);
            })
        })?;
        if let Some(run) = outcome.run() {
            state
                .history
                .add(&run)
                .map_err(|e| format!("Cleaned, but the history couldn't be saved: {e}"))?;
        }
        Ok(outcome)
    })
    .await
}

#[tauri::command]
async fn empty_bin(state: Shared<'_>) -> Result<(), String> {
    let state = state.inner().clone();
    background(move || {
        let _busy = Busy::start(&state.busy)?;
        state.with(Session::empty_bin)?
    })
    .await
}

#[tauri::command(async)]
fn history(state: Shared<'_>) -> Vec<Run> {
    state.history.runs()
}

/// Only brings back things this program recycled itself.
#[tauri::command(async)]
fn restore(state: Shared<'_>, path: PathBuf) -> Result<(), String> {
    if !state.history.recycled(&path) {
        return Err("Headroom didn't recycle that.".into());
    }
    let _busy = Busy::start(&state.busy)?;
    recycle::restore(&path)
}

fn reveal(path: &Path) -> Result<(), String> {
    // Names can't contain quotes on Windows, so quoting is enough.
    let opened = sys::shell_open(
        "open",
        "explorer.exe",
        &format!("/select,\"{}\"", path.display()),
    );
    opened
        .then_some(())
        .ok_or_else(|| "File Explorer wouldn't open.".into())
}

#[tauri::command(async)]
fn reveal_item(state: Shared<'_>, id: u32) -> Result<(), String> {
    reveal(&item_path(&state, id)?)
}

#[tauri::command(async)]
fn reveal_dir(state: Shared<'_>, dir: u32) -> Result<(), String> {
    let path = state.with(|s| ((dir as usize) < s.tree.dirs.len()).then(|| s.tree.path(dir)))?;
    reveal(&path.ok_or("That folder isn't in the last scan.")?)
}

/// Starts a program's own uninstaller. The window names the program, never a command to run.
#[tauri::command(async)]
fn uninstall(state: Shared<'_>, id: String) -> Result<(), String> {
    state.with(|s| match s.apps.iter().find(|a| a.id == id) {
        Some(app) => headroom_core::apps::uninstall(app),
        None => Err("That program isn't in the list any more.".into()),
    })?
}

#[tauri::command(async)]
fn refresh_apps(state: Shared<'_>) -> Result<(), String> {
    state.with(Session::refresh_apps)
}

#[tauri::command(async)]
fn open_settings(page: &str) -> Result<(), String> {
    let target = match page {
        "storage" => "ms-settings:storagesense",
        "apps" => "ms-settings:appsfeatures",
        _ => return Err("Unknown page.".into()),
    };
    sys::shell_open("open", target, "")
        .then_some(())
        .ok_or_else(|| "Settings wouldn't open.".into())
}

#[tauri::command(async)]
fn restart_as_admin(app: AppHandle) -> Result<(), String> {
    let exe = sys::exe_path().ok_or("Couldn't find Headroom's own program file.")?;
    if sys::shell_open("runas", &exe.to_string_lossy(), RESTARTED) {
        app.exit(0);
        return Ok(());
    }
    Err("Windows didn't grant administrator rights, so nothing changed.".into())
}

fn main() {
    let mut builder = tauri::Builder::default();
    // A copy restarted with more rights must not mistake the closing one for itself.
    if !std::env::args().any(|a| a == RESTARTED) {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }));
    }
    builder
        .setup(|app| {
            let folder = app.path().app_local_data_dir()?;
            app.manage(Arc::new(App {
                session: Mutex::default(),
                progress: Mutex::default(),
                busy: AtomicBool::new(false),
                history: History::at(&folder),
            }));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            status,
            scan,
            cancel_scan,
            report,
            browse,
            open_in,
            clean,
            empty_bin,
            history,
            restore,
            reveal_item,
            reveal_dir,
            open_settings,
            uninstall,
            refresh_apps,
            restart_as_admin
        ])
        .run(tauri::generate_context!())
        .expect("Headroom couldn't start");
}
