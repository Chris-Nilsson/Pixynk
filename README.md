# Pixynk

Compare, sync and verify photo folders.

<!-- Screenshot of the comparison: ![Pixynk comparing two photo folders](docs/screenshots/comparison.png) -->

## Why Pixynk

A photo library is often the most personal data we have: decades of family
pictures, edited RAW files and originals that cannot be taken again. Keeping a
copy on a second disk or a NAS is easy to set up with a general sync tool, but
hard to trust. The tool shows a long list of files, and you have to guess why
they differ and what will happen when you press the button.

Pixynk was written to replace that guesswork. It keeps two folders in step,
either when you start it yourself or automatically on a schedule, and it puts
understanding and safety before speed. It copies all kinds of files, such as
videos and documents, and works for any sync job, but it is designed
specifically for photographers and their needs.

The Swedish creator of this software, Christian Nilsson, has 30 years experience 
in the photo industry, including 20 years as a reviewer of photo equipment and photo 
software for major Swedish photo magazines. Pixynk has been thoroughly tested but 
suggestions on improvements are always welcome.

## What makes it different

**It explains the difference, not just that there is one.** When two versions
of a file differ, Pixynk says how: only the modified date, only the photo
information (such as keywords or the camera's metadata), or the picture itself.
For pictures it opens both versions side by side and describes the change in
words, for example that one is brighter, black and white or rotated, and circles
the places that differ the most.

**It notices when something looks wrong.** A photo date that is invalid, a
modified date in the future or a date that does not match the folder name gets a
warning, and Pixynk suggests which version is probably the right one.

**Nothing happens until you choose it.** The comparison only reads, and the code
that compares is checked at every build so that it can never write, move or
delete a file. Copying is off until you allow it for a pair of folders, and you
see exactly which files will be copied before anything starts.

**Every copy is verified.** After copying, Pixynk reads each copy back and
compares it with the original. A copy that does not match is set aside and
copied once more. Many sync tools can verify copies, but leave it off by
default.

**Nothing is deleted for good.** A file that is replaced or removed goes to a
trash folder on the same disk, with Undo and Restore. Only you can empty it.

**Schedules that run by themselves.** Set up as many schedules as you like, for
example every evening at 22:00 or on chosen weekdays, and Pixynk runs them through
Windows Task Scheduler, also when the app is closed. A schedule copies from
Source to Target, or keeps both sides in sync. It never replaces a newer file
with an older one, and when the same file has changed on both sides, or a lot of
files have suddenly disappeared from one side, it stops and waits for you
instead of guessing. The start page shows the next runs and how far a running
schedule has come, and a notification tells you when it is done. You can pause a
run and continue later, even after a restart.

**Verify the whole library.** Verify reads every file on both sides and compares
the contents, so you know the backup is really a copy and not just a list of
names. A file whose content has changed since the last check without its size or
date changing is flagged, which can be a sign of a damaged file.

**Private by design.** Pixynk never connects to the internet, collects no
statistics and changes no Windows settings, apart from the entries it needs for
schedules and notifications.

**Photo and video formats shown and compared:**

- JPEG, PNG, GIF, BMP, WebP and AVIF
- TIFF with 8 or 16 bits, with the picture's own colour profile
- RAW files from most cameras, such as NEF, CR2, CR3, ARW, RAF and DNG (read
  with ExifTool)
- HEIC and HEIF, if the HEIF extension is installed in Windows
- PSD, using the preview Photoshop saved in the file
- MOV, MP4, AVI, WMV, 3GP and other video that Windows can play (a frame from
  the first second)

<!-- Screenshots:
![Two versions side by side](docs/screenshots/side-by-side.png)
![The report after a run](docs/screenshots/report.png)
![A schedule](docs/screenshots/schedule.png)
-->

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

- Source and Target can be on the same computer, another disk or a network share
  such as a NAS.
- Files are paired by place and name. Names that differ only in upper and lower
  case count as the same file, as in Windows.
- Side-by-side view of both versions, with the difference described in words.
- Start a copy yourself, or create any number of schedules that run automatically,
  one way or in both directions, with pause and resume.
- One report per run, with Undo for copied files and Restore from the trash.
- Verify: read every file on both sides and compare the contents.
- Swedish and English.

## Download and run

Pixynk is built by GitHub Actions. Unzip the whole `Pixynk <version>` folder.
`Pixynk.exe` sits next to `exiftool`, needed for RAW files, and `rclone`, which
does the copying. The licenses are in the `Licenses` folder.

A good place for the folder is `%LOCALAPPDATA%\Programs` (paste it into the
address bar in File Explorer). It needs no administrator rights. Avoid Downloads
and the Desktop, where the folder is easily deleted or moved. Right-click
`Pixynk.exe` and choose "Pin to Start".

Schedules in Task Scheduler point to the `Pixynk.exe` you opened last. If you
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
