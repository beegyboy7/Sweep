# Smart Downloads Organizer

A native Rust rewrite of the Smart Downloads Organizer v3.0 utility for keeping your Downloads folder clean, finding duplicate files, and tracking large files. The desktop GUI is the default mode; an interactive CLI and one-shot command-line flags are included as well.

## Features

- **Automatic sorting by category** — organizes files into folders (`Изображения` / Images, `Видео` / Video, `Аудио` / Audio, `Документы` / Documents, `Архивы` / Archives, `Установщики` / Installers, `Код_и_данные` / Code & Data, `Шрифты` / Fonts, `Другое` / Other).
- **Safe by default** — skips incomplete downloads (`.crdownload`, `.part`, `.tmp`, `.opdownload`, `.download`) and system files, and never overwrites existing files on name collisions (`file (1).ext`).
- **Undo support** — saves a `.last_sort_log.json` journal so you can revert the last sort and clean up any empty folders with one click. Journals written by the Python version are compatible.
- **Duplicate finder** — matches files by size first, then by a fast partial hash, and finally by full `SHA-256`. Copies can be safely moved to `_Дубликаты` instead of being deleted.
- **Large file scanner** — lists the largest files in the folder with a configurable threshold in MB.
- **Background auto-sorting** — periodically checks the folder and sorts newly completed downloads automatically.
- **Dual interface** — native desktop GUI (egui/eframe, dark theme, RU/EN language switch, progress bar, log console) and full CLI support.

## Rust Version (main)

The Rust source lives in [`rust/`](rust). It was built and tested with Rust 1.101 stable.

### Ready-to-run executable

`rust\dist\SmartDownloadsOrganizer.exe` is the release build. No Python installation or other runtime is needed.

### Build from source

```powershell
cd rust
cargo build --release
```

The executable is written to `rust\target\release\SmartDownloadsOrganizer.exe`. Run `cargo test` to execute the unit and integration tests.

### Usage

```powershell
# GUI mode (default, opens ~/Downloads)
.\rust\dist\SmartDownloadsOrganizer.exe

# Interactive CLI menu
.\rust\dist\SmartDownloadsOrganizer.exe --cli

# One-shot actions
.\rust\dist\SmartDownloadsOrganizer.exe --dry-run
.\rust\dist\SmartDownloadsOrganizer.exe --apply
.\rust\dist\SmartDownloadsOrganizer.exe --undo
.\rust\dist\SmartDownloadsOrganizer.exe --duplicates
.\rust\dist\SmartDownloadsOrganizer.exe --move-duplicates
.\rust\dist\SmartDownloadsOrganizer.exe --large-mb 200
.\rust\dist\SmartDownloadsOrganizer.exe --watch 10

# Work with a different folder
.\rust\dist\SmartDownloadsOrganizer.exe --path "D:\Downloads"
```

When started by double-click, the console window is hidden automatically; when started from a terminal, CLI output stays visible.

## Python Version (legacy)

The original `smart_downloads_organizer.py` is kept unchanged for reference. It requires Python 3.10+ and the standard library only.

```bash
python smart_downloads_organizer.py          # GUI
python smart_downloads_organizer.py --cli    # interactive CLI
```

To build the legacy Python executable with PyInstaller:

```powershell
pip install pyinstaller
pyinstaller --onefile --windowed --clean --name "SmartDownloadsOrganizer" smart_downloads_organizer.py
```

The legacy build output is written to `dist\SmartDownloadsOrganizer.exe`.
