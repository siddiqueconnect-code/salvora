# Third-party notices

Salvora bundles the following separate program. Salvora runs it as an
independent process; it is not linked into Salvora.

## Recovery engine (`engine/salvora-engine.exe`)
- Program: PhotoRec, part of TestDisk, unmodified (the executable is renamed only)
- Copyright (C) Christophe Grenier <grenier@cgsecurity.org>, CGSecurity
- License: GNU General Public License, version 2 or later (`third-party/GPL-2.0.txt`)
- Complete source code: https://www.cgsecurity.org/testdisk-7.2.tar.bz2
  (also attached to every Salvora build) and https://github.com/cgsecurity/testdisk

## Rust crates
Tauri, serde, sysinfo, notify, walkdir, sha2, chrono, uuid, windows-sys: MIT and/or Apache-2.0.

## What the GPL still requires when you distribute Salvora
1. Ship this notice and the GPL text with the installer (done automatically: `engine/THIRD-PARTY-NOTICES.txt` and `engine/GPL-2.0.txt`).
2. Make the engine's source code available to anyone who receives the installer (the build attaches the source tarball).
3. Do not remove copyright notices from the engine files themselves.
4. Do not use the names "PhotoRec", "TestDisk" or "CGSecurity" to market Salvora.
