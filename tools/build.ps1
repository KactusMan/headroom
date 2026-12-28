# Builds the installer. Uses the toolchain on PATH, or pass where it lives.
param([string]$RustDir, [string]$MingwBin, [string]$TargetDir, [string]$TauriCli)
$ErrorActionPreference = 'Stop'
if ($RustDir) {
    $env:CARGO_HOME = "$RustDir\cargo"; $env:RUSTUP_HOME = "$RustDir\rustup"
    $env:PATH = "$RustDir\cargo\bin;$env:PATH"
}
if ($MingwBin) { $env:PATH = "$MingwBin;$env:PATH" }
if ($TargetDir) { $env:CARGO_TARGET_DIR = $TargetDir }
Push-Location "$PSScriptRoot\..\app"
try {
    if ($TauriCli) { node $TauriCli build } else { cargo tauri build }
    if ($LASTEXITCODE) { throw "The build failed." }
} finally { Pop-Location }
