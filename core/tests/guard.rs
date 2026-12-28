use std::path::{Path, PathBuf};
use std::process::Command;

use headroom_core::guard::{Refusal, cache_file, no_links, personal, personal_location};
use headroom_core::places::Places;

fn places() -> Places {
    let me = PathBuf::from(r"C:\Users\Sam");
    Places {
        local: me.join(r"AppData\Local"),
        roaming: me.join(r"AppData\Roaming"),
        windows: r"C:\Windows".into(),
        program_data: r"C:\ProgramData".into(),
        personal: ["Desktop", "Documents", "Downloads", "Videos"]
            .iter()
            .map(|n| me.join(n))
            .collect(),
        downloads: me.join("Downloads"),
        profile: me,
    }
}

fn check(path: &str) -> Result<(), Refusal> {
    personal_location(Path::new(path), &places())
}

#[test]
fn allows_ordinary_personal_files() {
    for path in [
        r"C:\Users\Sam\Videos\holiday.mp4",
        r"C:\Users\Sam\Downloads\setup.exe",
        r"C:\Users\Sam\code\site\node_modules",
        r"D:\recordings\2025\talk.mkv",
        r"D:\film.mp4",
    ] {
        assert_eq!(check(path), Ok(()), "{path}");
    }
}

#[test]
fn refuses_windows_and_programs_whatever_the_case() {
    for path in [
        r"C:\Windows\System32\kernel32.dll",
        r"c:\wInDoWs\Media\intro.mp4",
        r"C:\Windows",
        r"C:\Program Files\App\demo.mp4",
        r"C:\PROGRAM FILES (X86)\App\demo.mp4",
        r"C:\ProgramData\thing.zip",
        r"C:\$Recycle.Bin\S-1\$R1.mp4",
        r"C:\xampp\phpMyAdmin\vendor",
        r"D:\SteamLibrary\steamapps\intro.mp4",
        r"E:\Windows\old.iso",
        r"\\?\C:\Windows\big.iso",
    ] {
        assert_eq!(check(path), Err(Refusal::System), "{path}");
    }
}

#[test]
fn refuses_app_data() {
    assert_eq!(
        check(r"C:\Users\Sam\AppData\Local\App\clip.mp4"),
        Err(Refusal::AppData)
    );
    assert_eq!(
        check(r"C:\Users\Someone\AppData\Roaming\x.zip"),
        Err(Refusal::AppData)
    );
}

#[test]
fn refuses_whole_folders_and_anything_containing_them() {
    for path in [
        r"C:\",
        r"C:\Users",
        r"C:\Users\Sam",
        r"C:\Users\Other",
        r"C:\Users\Sam\Downloads",
        r"C:\Users\Sam\Desktop",
    ] {
        assert_eq!(check(path), Err(Refusal::WholeFolder), "{path}");
    }
}

#[test]
fn refuses_secrets_and_virtual_machines() {
    for path in [
        r"C:\Users\Sam\Documents\passwords.kdbx",
        r"C:\Users\Sam\Documents\mail.PST",
        r"D:\vm\ubuntu.vhdx",
        r"C:\Users\Sam\.ssh\backup.zip",
        r"C:\Users\Sam\code\.git\objects.zip",
    ] {
        assert_eq!(check(path), Err(Refusal::Sensitive), "{path}");
    }
}

#[test]
fn refuses_tricky_paths() {
    for path in [
        r"C:\Users\Sam\Videos\..\..\..\Windows\a.mp4",
        r"Videos\a.mp4",
        r"\Users\Sam\a.mp4",
        r"\\server\share\a.mp4",
        r"\\.\PhysicalDrive0",
        r"C:\Users\Sam\a.mp4:hidden",
        r"C:\Users\Sam\*",
        "",
    ] {
        assert_eq!(check(path), Err(Refusal::NotAbsolute), "{path}");
    }
}

#[test]
fn cache_files_must_be_strictly_inside_a_named_cache() {
    let roots = [PathBuf::from(r"C:\Users\Sam\AppData\Local\Temp")];
    let test = |p: &str| cache_file(Path::new(p), &roots);
    assert_eq!(test(r"C:\Users\Sam\AppData\Local\Temp\a\b.tmp"), Ok(()));
    assert_eq!(
        test(r"C:\Users\Sam\AppData\Local\Temp"),
        Err(Refusal::OutsideCache)
    );
    assert_eq!(
        test(r"C:\Users\Sam\AppData\Local\Temporary\b.tmp"),
        Err(Refusal::OutsideCache)
    );
    assert_eq!(
        test(r"C:\Users\Sam\AppData\Local\Temp\..\x"),
        Err(Refusal::NotAbsolute)
    );
    // A rule that somehow named a drive or a top-level folder is not honoured.
    assert!(cache_file(Path::new(r"C:\a.txt"), &[PathBuf::from(r"C:\")]).is_err());
    assert!(cache_file(Path::new(r"C:\Users\a.txt"), &[PathBuf::from(r"C:\Users")]).is_err());
}

#[test]
fn refuses_to_go_through_a_junction() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    let link = dir.path().join("link");
    std::fs::create_dir(&real).unwrap();
    std::fs::write(real.join("precious.mp4"), "x").unwrap();
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&link)
        .arg(&real)
        .output()
        .unwrap();
    assert!(made.status.success());

    assert_eq!(no_links(&real.join("precious.mp4")), Ok(()));
    assert_eq!(
        no_links(&link.join("precious.mp4")),
        Err(Refusal::LinkInPath)
    );
    assert_eq!(
        personal(&link.join("precious.mp4"), &places()),
        Err(Refusal::LinkInPath)
    );
}
