# <img src="ui/mark.svg" width="30" alt=""> Headroom

Frees up space on a Windows drive without guesswork. It finds what's filling the drive, explains it in plain
words, shows when you last used it, and removes only what you approve.

**[Try it in your browser](https://headroom-gilt.vercel.app)** · **[Download for Windows](https://github.com/KactusMan/headroom/releases/latest/download/Headroom-setup.exe)** (4 MB, Windows 10 and 11)

![Headroom's overview page on sample data](site/img/overview.png)

Built in Rust, with a small Tauri window. The installer isn't signed, so Windows shows a warning the first time.

## What it does

| Page | What you get |
| --- | --- |
| **Clean up** | Caches that apps rebuild by themselves: browsers, VS Code, Spotify, Discord, crash reports, Windows Update leftovers |
| **Your files** | Large files you haven't opened in a while, old installers and unfinished downloads |
| **Programs** | What's installed, when you last used it, its own uninstaller, and what it leaves in other folders |
| **Developer** | Every `node_modules`, build folder and Python environment by how long the project has been idle, plus package caches, the Android SDK and emulators |
| **Folders** | Every folder by size, with what it is and the right way to deal with it |
| **History** | Everything Headroom removed, with **Put back** for recycled items |

## How it knows a file is unused

| Signal | What it proves |
| --- | --- |
| Windows' Recent Items | You opened it yourself |
| NTFS last-read time | Something read it. A recent date may be a virus scan, but an old date means nothing has touched it since |
| Created and modified dates | When it arrived or last changed |

The window always says which signal it is relying on. If Windows isn't recording reads, it says so instead of
claiming a file was never opened. Scanning only lists folders, so it doesn't disturb these dates.

## Why it's safe

- **Your own files only ever go to the Recycle Bin.** If one wouldn't fit, Windows would normally delete it for
  good; Headroom cancels and leaves it alone.
- **Only things that can be recreated are deleted outright:** the named cache folders in
  [`rules.rs`](core/src/rules.rs), and project folders that still have the file that rebuilds them next to them.
- **A project in use is left whole.** If a dev server has anything open in `node_modules`, none of it is removed.
- **Everything is checked twice.** [`guard.rs`](core/src/guard.rs) checks again at the moment of deletion and
  refuses Windows, Program Files, AppData, password databases, mail archives, virtual disks and anything
  reached through a link. Files that changed since the scan, or are open, are skipped.
- **The window can't name a file to delete.** It sends item numbers from the last scan, never paths.
- **Headroom sends nothing anywhere.** It has no networking code, telemetry or account.

## Limits

- Files that aren't a recognised type aren't suggested, even if large. Look for those under *What's on it*.
- Put back works until the Recycle Bin is emptied. Cleared caches and developer files can't be put back.
- Windows doesn't record command-line tools being opened, so Git or Node.js show "No record".
- A last-read date can't tell you *who* read the file.
- Windows folders look larger than they are, because Windows links one file into several places.

## Build

Needs Rust (stable) and the [Tauri prerequisites](https://tauri.app/start/prerequisites/).

```powershell
cargo test -p headroom-core                              # includes real Recycle Bin round trips
cargo run --release -p headroom                          # run the app
cargo run --release -p headroom-core --example report -- C   # print a read-only report
./tools/build.ps1                                        # make the installer
```

## Layout

```
core/    the engine: scan, usage evidence, safety guard, cleaning, undo (no UI)
app/     the Tauri shell: commands and window setup
ui/      the interface: plain HTML, CSS and JavaScript, no build step
site/    the website; tools/build-site.mjs adds the interface to it, running on sample data
tools/   builds, plus a script that drives the real window for testing
```

## The look

"Headroom" is the word on low-bridge signs that tells drivers how much space there is. The colours, the lettering
and the two arrowheads come from those signs. Yellow means one thing in the app: space you can get back.

Typeface: [Overpass](https://github.com/RedHatOfficial/Overpass), SIL Open Font License. Photographs on the website
are CC BY 2.0 and credited in its footer.
