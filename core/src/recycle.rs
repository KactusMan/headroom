//! Sends items to the Recycle Bin, and brings them back.
//!
//! Windows quietly deletes for good when something doesn't fit in the bin. [`send`] refuses instead:
//! it watches each delete as it starts and cancels any that isn't really a recycle.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use windows::Win32::Foundation::{E_ABORT, HWND};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::*;
use windows::core::{HRESULT, HSTRING, PCWSTR, Ref, Result as WinResult, implement};

use crate::places::{drive_letter, same, verbatim};
use crate::sys;

#[derive(Default)]
struct Seen {
    would_be_permanent: Cell<bool>,
    failed: Cell<i32>,
}

#[implement(IFileOperationProgressSink)]
struct Watch(Rc<Seen>);

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Watch_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> WinResult<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            self.0.would_be_permanent.set(true);
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        result: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        if result.is_err() {
            self.0.failed.set(result.0);
        }
        Ok(())
    }
    fn StartOperations(&self) -> WinResult<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> WinResult<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> WinResult<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> WinResult<()> {
        Ok(())
    }
}

/// Recycles each path in turn, checking it with `allow` right before acting.
/// `done` hears about every outcome as it happens.
pub fn send(
    paths: Vec<PathBuf>,
    allow: impl Fn(usize, &Path) -> Result<(), String> + Send,
    mut done: impl FnMut(usize, Result<(), String>) + Send,
) {
    // The shell insists on its own single-threaded COM apartment.
    std::thread::scope(|scope| {
        scope.spawn(move || unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            for (index, path) in paths.iter().enumerate() {
                let result = allow(index, path).and_then(|()| recycle_one(path));
                done(index, result);
            }
            if com.is_ok() {
                CoUninitialize();
            }
        });
    });
}

unsafe fn recycle_one(path: &Path) -> Result<(), String> {
    let seen = Rc::new(Seen::default());
    let run = || -> WinResult<bool> {
        unsafe {
            let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            operation.SetOwnerWindow(HWND::default())?;
            operation.SetOperationFlags(
                FOF_ALLOWUNDO
                    | FOF_NO_UI
                    | FOF_NORECURSEREPARSE
                    | FOFX_RECYCLEONDELETE
                    | FOFX_EARLYFAILURE,
            )?;
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
            let watch: IFileOperationProgressSink = Watch(seen.clone()).into();
            operation.DeleteItem(&item, &watch)?;
            operation.PerformOperations()?;
            Ok(operation.GetAnyOperationsAborted()?.as_bool())
        }
    };
    let result = run();
    if seen.would_be_permanent.get() {
        return Err("It won't fit in the Recycle Bin, so it was left alone.".into());
    }
    let failure = match (result, seen.failed.get()) {
        (_, code) if code != 0 => Some(HRESULT(code)),
        (Err(e), _) => Some(e.code()),
        (Ok(true), _) => Some(E_ABORT),
        (Ok(false), _) => None,
    };
    // Believe the disk, not the return code.
    match (failure, std::fs::symlink_metadata(verbatim(path)).is_ok()) {
        (None, false) => Ok(()),
        (Some(code), true) if code.0 as u32 == 0x8007_0020 || code.0 as u32 == 0x8027_0027 => {
            Err("It's open in another program.".into())
        }
        (Some(code), true) => Err(format!("Windows wouldn't move it: {}", code.message())),
        (Some(code), false) => Err(format!("Windows reported a problem: {}", code.message())),
        (None, true) => Err("Windows left it in place without saying why.".into()),
    }
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct Bin {
    pub size: u64,
    pub count: u64,
    /// The most this drive's bin holds before Windows starts throwing out the oldest items.
    pub capacity: Option<u64>,
}

pub fn bin(letter: char) -> Bin {
    let mut info = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    let root = HSTRING::from(format!(r"{letter}:\"));
    let known = unsafe { SHQueryRecycleBinW(&root, &mut info) }.is_ok();
    let settings = sys::volume_guid(letter).and_then(|guid| {
        sys::Key::user(&format!(
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{guid}"
        ))
    });
    let off = settings.as_ref().and_then(|k| k.number("NukeOnDelete")) == Some(1);
    let megabytes = settings.and_then(|k| k.number("MaxCapacity"));
    Bin {
        size: if known { info.i64Size as u64 } else { 0 },
        count: if known { info.i64NumItems as u64 } else { 0 },
        capacity: if off {
            Some(0)
        } else {
            megabytes.map(|mb| u64::from(mb) << 20)
        },
    }
}

/// Permanently deletes everything in one drive's bin.
pub fn empty(letter: char) -> Result<(), String> {
    let root = HSTRING::from(format!(r"{letter}:\"));
    unsafe {
        SHEmptyRecycleBinW(
            None,
            &root,
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        )
    }
    .map_err(|e| e.message())
}

/// One entry in the bin: the `$I…` note about where it came from, and the `$R…` item itself.
struct Entry {
    note: PathBuf,
    item: PathBuf,
    original: PathBuf,
    deleted: i64,
}

fn parse_note(data: &[u8]) -> Option<(PathBuf, i64)> {
    let number = |at: usize| Some(u64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?));
    let start = match number(0)? {
        1 => 24,
        2 => 28,
        _ => return None,
    };
    let units: Vec<u16> = data
        .get(start..)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    Some((
        PathBuf::from(sys::from_wide(&units)),
        sys::from_filetime(number(16)?)?,
    ))
}

fn entries(letter: char) -> Vec<Entry> {
    let mut found = Vec::new();
    let bins = std::fs::read_dir(format!(r"{letter}:\$Recycle.Bin"));
    for person in bins.into_iter().flatten().flatten() {
        for file in std::fs::read_dir(person.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = file.file_name().to_string_lossy().into_owned();
            let Some(rest) = name.strip_prefix("$I") else {
                continue;
            };
            let item = person.path().join(format!("$R{rest}"));
            if let Some((original, deleted)) =
                std::fs::read(file.path()).ok().and_then(|d| parse_note(&d))
            {
                found.push(Entry {
                    note: file.path(),
                    item,
                    original,
                    deleted,
                });
            }
        }
    }
    found
}

/// Puts the most recently deleted item from `original` back where it was. Never overwrites.
pub fn restore(original: &Path) -> Result<(), String> {
    let letter = drive_letter(original).ok_or("That path isn't on a local drive.")?;
    let entry = entries(letter)
        .into_iter()
        .filter(|e| same(&e.original, original) && std::fs::symlink_metadata(&e.item).is_ok())
        .max_by_key(|e| e.deleted)
        .ok_or("It's no longer in the Recycle Bin.")?;
    let target = verbatim(original);
    if std::fs::symlink_metadata(&target).is_ok() {
        return Err("Something with the same name is already there.".into());
    }
    if let Some(folder) = target.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&entry.item, &target).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&entry.note);
    Ok(())
}
