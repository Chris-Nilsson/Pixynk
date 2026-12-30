# Pixynk

Compare, sync and verify photo folders.

Pixynk is a Windows app that compares two photo folders, Source and Target,
explains every difference in plain words and copies exactly what you choose.
Every copy is read back and checked against the original. The folders can be on
the same computer, on another disk or on a network share such as a NAS.

The app is in Swedish and English, and follows the language you pick in the app.

## Ground rules

- **Comparing changes nothing.** The comparison only reads. The code that
  compares can never copy, change, move or delete anything in the folders.
- **Nothing is deleted for good by the app.** Files that are replaced or removed
  go to a trash folder on the same disk ("Pixynk papperskorg" on Swedish
  Windows, otherwise "Pixynk trashbin"). Only you can empty it.
- **Every copy is verified.** A copy that does not match is set aside in the
  trash folder, and the file is copied and verified once more.
- **Copying is off until you allow it** for each pair of folders.
- **No internet.** Pixynk never connects to the internet and collects no
  statistics.
- **No Windows settings are changed.** Apart from the folders you copy to, the
  app writes only to its own folder, its trash folders, Task Scheduler when you
  save a schedule, and the app name for notifications in the registry.

## Features

- Pairs files by place and name, and tells whether only the date, only the
  photo metadata or the image itself differs. RAW files are read with ExifTool.
- Side-by-side view of both versions, with the difference described in words.
- Copy one way or keep both sides in sync with a schedule, with pause and resume.
- One report per run, with Undo for copied files and Restore from the trash.
- Verify: read every file on both sides and compare the contents.

## Download and run

Pixynk is built by GitHub Actions. Unzip the whole `Pixynk <version>` folder.
`pixynk.exe` sits next to `exiftool`, needed for RAW files, and `rclone`, which
does the copying. The licenses are in the `Licenses` folder.

A good place for the folder is `%LOCALAPPDATA%\Programs` (paste it into the
address bar in File Explorer). It needs no administrator rights. Avoid Downloads
and the Desktop, where the folder is easily deleted or moved. Right-click
`pixynk.exe` and choose "Pin to Start".

Schedules in Task Scheduler point to the `pixynk.exe` you opened last. If you
move the folder, open Pixynk once from the new place so the schedules follow.

The app is not signed, so Windows SmartScreen may warn the first time.

## Building

The build runs on request in GitHub Actions (`.github/workflows/bygg.yml`) and
stops if

- a library is younger than 14 days, yanked or not from crates.io
- `Cargo.lock` does not match
- a library has a known security advisory
- code outside the allowed files uses a function that can write, move or delete
  files (`verktyg/kontrollera_skrivskydd.py`)
- the app connects to another computer during the test run
- a test in the real window fails or changes the test folders

The front end is plain TypeScript compiled with the standalone `tsc`, without
Node.js or npm. The source code and comments are in Swedish.

| Folder | Contents |
| --- | --- |
| `crates/karna` | The comparison core, read-only, without Tauri |
| `crates/tjanst` | Folder selection, profiles, schedules and runs |
| `crates/kopiera` | Copying with rclone, the trash folder and verification |
| `crates/testdata` | Made-up test folders, used only by the tests |
| `src-tauri` | The window and its commands |
| `ui` | The user interface in TypeScript |
| `verktyg` | Checks and window tests run by the build |

## License

MIT, see [LICENSE](LICENSE). The licenses for the Rust libraries, rclone and
its Go modules, ExifTool and Strawberry Perl ship with the app in the
`Licenses` folder. Pixynk was called Bildsynk before version 1.0.
