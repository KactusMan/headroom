use headroom_core::apps::split_command;

fn check(command: &str, exe: &str, args: &str) {
    assert_eq!(
        split_command(command),
        Some((exe.to_string(), args.to_string())),
        "{command}"
    );
}

#[test]
fn splits_the_uninstall_commands_windows_really_stores() {
    check(
        r#""C:\Program Files\Git\unins000.exe""#,
        r"C:\Program Files\Git\unins000.exe",
        "",
    );
    check(
        r#""C:\a b\Update.exe" --uninstall"#,
        r"C:\a b\Update.exe",
        "--uninstall",
    );
    // Android Studio leaves the spaces unquoted.
    check(
        r"C:\Program Files\Android\Android Studio\uninstall.exe",
        r"C:\Program Files\Android\Android Studio\uninstall.exe",
        "",
    );
    check(
        r"C:\WINDOWS\system32\Pad\Uninstap.exe ADDREMOVE",
        r"C:\WINDOWS\system32\Pad\Uninstap.exe",
        "ADDREMOVE",
    );
}

#[test]
fn windows_installer_entries_always_uninstall() {
    // /I would open "change or repair" instead.
    check("MsiExec.exe /I{61B4-X}", "msiexec.exe", "/X{61B4-X}");
    check("MsiExec.exe /X{61B4-X}", "msiexec.exe", "/X{61B4-X}");
}

#[test]
fn odd_commands_are_refused_without_panicking() {
    for odd in [
        "",
        "\"",
        "rundll32 thing",
        "MsiExec.exe",
        "msiexec.exe }{",
        "msiexec.exe {",
    ] {
        assert_eq!(split_command(odd), None, "{odd}");
    }
}
