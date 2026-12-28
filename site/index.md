# Headroom, a free Windows drive cleaner

Headroom frees up space on a Windows drive without guesswork. It explains what's filling the drive in plain words, shows when each file, program and project was last used, and removes only what you approve.

- Download: https://github.com/KactusMan/headroom/releases/latest/download/Headroom-setup.exe (4 MB, Windows 10 and 11, 64-bit)
- Try it in a browser on sample data: https://headroom-gilt.vercel.app/app/
- Source code: https://github.com/KactusMan/headroom
- Price: free

## What it finds

- **Programs you forgot.** When you last used each one, its own uninstaller, and what it leaves in other folders.
- **Developer files.** node_modules, build folders, Python environments, package caches, the Android SDK and emulators, longest unused first.
- **App leftovers.** Browser, Spotify, Discord, Slack and VS Code caches, crash reports and old Windows Update downloads.
- **Your own large files.** Videos, installers and unfinished downloads you haven't opened in a while.

## How it knows something is unused

It checks whether you opened it (Windows' Recent Items list), whether anything has read it (the last-read date), and when it last changed. It always shows which of these it is going by.

## What it won't touch

Windows itself, program files, app settings, saved sign-ins, password vaults, mail archives, virtual machines, SSH keys, Git history and files that are open.

## How it removes things

A person's own files go to the Recycle Bin and can be put back. Caches and developer files are deleted for good, because they can be downloaded or made again. Nothing personal is ever selected automatically.

## Questions

**Why does Windows warn about the installer?** It isn't signed with a paid certificate. Choose "More info", then "Run anyway", or build it from source.

**Does it send anything anywhere?** No. There is no account and no tracking, and file names never leave the PC.

**Does it work on other drives?** Yes, on any built-in or USB drive.

## More

- [About](https://headroom-gilt.vercel.app/about)
- [Contact](https://headroom-gilt.vercel.app/contact)
- [Privacy](https://headroom-gilt.vercel.app/privacy)
- [Guide for AI agents](https://headroom-gilt.vercel.app/llms.txt)
