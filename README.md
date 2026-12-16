<p align="center"><img src="branding/logo.svg" width="96" alt="Salvora logo"></p>
<h1 align="center">Salvora</h1>
<p align="center">Recover lost files from SSD, HDD, USB and memory cards, and monitor important folders for unwanted changes.</p>

![Recover screen](branding/screenshot-recover.png)

## Features

**Recover files**
- Pick a drive (C:, D:, USB, SD card), a whole physical disk, or a disk image (.dd/.img)
- Choose what to recover: Photos, Videos, Documents, Audio, Archives, Email & databases, or everything (480+ formats)
- Quick scan (free space only) or full scan (whole drive, after formatting), optional deep scan
- Live progress: percentage and time left (with engine 7.3+), files found by type, latest files
- Refuses to save recovered files to the drive being scanned

**Integrity monitor (FIM)**
- Create a baseline: SHA-256 fingerprint of every file in chosen folders (with exclusions)
- "Check now" shows every file that was added, modified or removed since the baseline
- "Watch live" raises an alert the moment a monitored file changes
- Export reports to CSV, accept changes as the new baseline

![Integrity monitor](branding/screenshot-fim.png)

## How it is built

| Part | Technology |
|---|---|
| Front end | HTML, CSS, JavaScript (`ui/`) |
| Desktop shell + backend | [Tauri 2](https://tauri.app) and Rust (`src-tauri/`) |
| Recovery engine | [PhotoRec](https://www.cgsecurity.org/wiki/PhotoRec) by CGSecurity, run in its non-interactive `/cmd` mode |
| FIM | Rust: `walkdir`, `sha2`, `notify` |

`src-tauri/src/recovery.rs` turns the user's choices into a PhotoRec command such as
`photorec_win.exe /log /d <out> /cmd \\.\E: options,keep_corrupted_file_no,paranoid,fileopt,everything,disable,jpg,enable,freespace,search`
and watches the output folder (plus the JSON progress log on PhotoRec 7.3+) to update the UI.

## Build (Windows)

Requirements: [Rust](https://rustup.rs), [Node.js 20+](https://nodejs.org), WebView2 (already in Windows 10/11).

```powershell
powershell -ExecutionPolicy Bypass -File scripts\fetch-engine.ps1   # downloads PhotoRec into .\engine
npm install
npx tauri dev      # run in development (start the terminal as Administrator)
npx tauri build    # installer in src-tauri\target\release\bundle\
```

Every push to GitHub also builds the Windows installer automatically (`.github/workflows/build.yml`). Pushing a tag like `v0.1.0` publishes a release.

Salvora asks for Administrator rights on start because reading a disk directly needs them.

Linux development: install `testdisk` (`sudo apt install testdisk`) and the [Tauri prerequisites](https://tauri.app/start/prerequisites/), then `npx tauri dev` with sudo.

## Preview the UI without building

Open `ui/index.html` in a browser. A mock backend fills in sample drives and results.

## License and credits

Salvora is free software under the **GNU General Public License v2 or later** (see `LICENSE`).
The recovery engine is **PhotoRec**, Copyright © Christophe Grenier, CGSecurity, also GPL-2.0-or-later.
Salvora is not affiliated with or endorsed by CGSecurity. "PhotoRec" and "TestDisk" are names of
CGSecurity's projects and are used here only to credit the engine. See `CREDITS.md`.
