use std::{env, fs, path::PathBuf};

fn main() {
    // The resource compiler can't read a path containing an apostrophe, so it gets a copy.
    println!("cargo:rerun-if-changed=icons/icon.ico");
    let icon = PathBuf::from(env::var("OUT_DIR").unwrap()).join("icon.ico");
    fs::copy("icons/icon.ico", &icon).expect("icons/icon.ico is missing");
    let windows = tauri_build::WindowsAttributes::new().window_icon_path(icon);
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).unwrap();
}
