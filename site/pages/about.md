---
title: About Headroom
description: Why Headroom exists, how its safety checks work, and who makes it.
---
# About Headroom

A full C: drive is a common problem with a frightening solution. Most of what fills it has a name like WinSxS or AppData, and nobody wants to be the person who deleted the wrong folder. Most cleaners answer that with a big button and no explanation.

Headroom explains instead. For everything it finds, it says what it is, what happens if you clear it, and when you last used it. Then you decide.

## The name

"Headroom" is the word on low-bridge signs that tells drivers how much space is left before they get stuck. The yellow and the two arrowheads in the logo come from those signs.

## How it stays safe

- Suggestions and permission are separate. One part of the program finds things that might be unneeded, and another decides whether they may be removed. The second one refuses anything it doesn't recognise.
- Everything is checked again at the moment of deletion. Files that are open, or that changed since the scan, are left alone.
- Your own files only go to the Recycle Bin. If a file wouldn't fit there, Headroom leaves it where it is.
- Automated tests cover these rules using real files, links and the real Recycle Bin.

## Who makes it

Headroom is made by [KactusMan](https://github.com/KactusMan), and written in Rust with Tauri. All of the [source code](https://github.com/KactusMan/headroom) is public, so you can check any of this yourself.
