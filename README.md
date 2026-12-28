# Sweep

A lightweight native Rust desktop utility for organizing your Downloads folder, finding duplicate files, and tracking large files. Ships as a single standalone `Sweep.exe` (~3.35 MB) with instant startup and minimal memory usage.

## Download

Grab the latest **`Sweep.exe`** from the [Releases](https://github.com/beegyboy7/Sweep/releases/latest) page. No installer or external runtimes required.

## Features

- **Smart category sorting** — automatically organizes files into clean folders (Images, Video, Audio, Documents, Archives, Installers, Code & Data, Fonts, Other).
- **Safe by default** — skips incomplete downloads (`.crdownload`, `.part`, `.tmp`, `.opdownload`, `.download`) and system files, and never overwrites existing files on name collisions (`file (1).ext`).
- **One-click undo** — records moves in `.last_sort_log.json` so you can revert the last sort cleanly.
- **Background auto-sort** — optional 5-second folder watcher toggle right inside `Overview`.
- **Fast duplicate finder** — two-stage SHA-256 hashing (64 KB prefix check followed by full hash) to identify exact copies quickly and move them into `Дубликаты`.
- **Large file scanner** — lists the heaviest files across subfolders above a custom MB threshold.
- **Static dark UI & custom themes** — built with native Windows 11 typography, unified accent buttons, and no overlapping outer scrollbars. Includes an `Appearance` tab with:
  - 4 theme presets (`Midnight`, `Obsidian`, `Slate`, `Light`)
  - 6 accent colors
  - Adjustable corner rounding and UI scaling
- **Bilingual interface** — instant `RU` / `EN` language switcher.

## CLI Usage

The desktop GUI launches by default. You can also run `Sweep.exe` directly from a terminal with flags:

```powershell
Sweep.exe --path "C:\Users\You\Downloads" --dry-run
Sweep.exe --path "C:\Users\You\Downloads" --apply
Sweep.exe --path "C:\Users\You\Downloads" --undo
Sweep.exe --path "C:\Users\You\Downloads" --duplicates
Sweep.exe --path "C:\Users\You\Downloads" --move-duplicates
Sweep.exe --path "C:\Users\You\Downloads" --large-mb 100
