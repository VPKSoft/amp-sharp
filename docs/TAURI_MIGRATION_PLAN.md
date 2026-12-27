# amp# → Tauri migration plan

Recreate [amp-multi](https://github.com/VPKSoft/amp-multi) (.NET 9, Eto.Forms, BASS) as a Tauri v2 application, based on [the VPKSoftOrg template](https://github.com/VPKSoftOrg/tauri_react_vite_ts_script_antd_i18next_tokio_styled_v2) (React 19, TypeScript, antd 6, styled-components, i18next, Rust/Tokio).

## 1. Decisions

| Question | Decision |
|---|---|
| Can Rust ↔ WebView2 handle the audio visualization? | **Yes.** Rust does the FFT and sends about 130 bytes per frame. The WebView only draws bars on a canvas. See [section 3](#3-audio-visualization). |
| Is a completely different UI solution needed? | **No.** React + antd in the Tauri WebView replaces Eto.Forms. |
| Where does the audio play? | In Rust only. The WebView never decodes or plays audio, so playback doesn't depend on the UI. |
| Audio library | `rodio` (output, mixing) + `symphonia` (decoding), replacing BASS. |
| Biased randomization | New algorithm: four groups of tracks with shares that total 100 %. It is not a port. See [section 4](#4-biased-randomization). |
| File formats | MP3, OGG, FLAC, WAV, M4A/AAC (AAC-LC) and AIFF. **WMA is dropped**; the README explains how to convert it ([section 11](#11-readme-text-converting-wma-files)). |
| Database | New SQLite schema through `sqlx`, with an importer that only reads the old database. |
| Code reuse | Port behavior, not code. The C# code has defects that must not be carried over ([section 5](#5-existing-defects-not-to-port)). |
| Repository | A new public repository created from the template. amp-multi stays available for fixes until the new version replaces it. |
| Platforms | Windows, Linux and macOS. Mobile is out of scope, although the template supports it. |

### Decisions for you

1. ~~Name and identifier~~ **Decided:** `amp#` and `net.vpksoft.amp`, in the repository `amp-sharp`. The `#` used to refer to C#; now it is the musical sharp. The identifier determines the data folder and must not change after the first release.
2. **Custom SVG icons and the 40+ individual color settings.** I recommend replacing them with light/dark themes, an accent color and visualizer colors.

## 2. Architecture

```
React UI (WebView)                         Rust
┌──────────────────────────┐  commands   ┌──────────────────────────────────┐
│ Track list, search, menus │ ─────────▶ │ Player actor (owns all state)     │
│ Player controls, dialogs  │ ◀───────── │  ├ queue + history + selection    │
│                           │   events   │  └ quiet hours, finish actions    │
│                           │            │ Audio engine (rodio + symphonia)  │
│ Visualizer <canvas>       │ ◀───────── │  └ sample tap → FFT thread        │
└──────────────────────────┘   Channel   │ Library: sqlx/SQLite, tags, scan  │
                                         └──────────────────────────────────┘
```

**Rules**

- Rust owns the truth. The UI sends an intent (`play_next`) and renders the state it receives. In the current app the playback thread calls back into the UI thread to choose the next track, which is the main structural problem to remove.
- One player actor (a Tokio task) receives commands through an `mpsc` channel. This replaces the locks, `volatile` fields and 100 ms polling loop in `PlaybackManager`.
- Domain code (`selection`, `queue`, `quiet_hours`, `search`, `track_name`) has no Tauri, audio or database dependency, so it can be unit tested. The clock and random generator are passed in.
- Queue changes are saved in one database transaction.

**Rust modules** (`src-tauri/src/`; `selection` and `queue` are in the crate `crates/amp_core`, and `library` and `import` in `crates/amp_library`, so they can't depend on Tauri)

| Module | Replaces | Content |
|---|---|---|
| `player/` | `PlaybackManager`, parts of `FormMain` | Actor, commands, state, history |
| `audio/` | ManagedBass, native BASS files | Decoder trait, output, sample tap |
| `spectrum/` | `ManagedBass.FftSignalProvider` | Window, FFT, bands, levels |
| `selection/` | `RandomWeighted`, `VPKSoft.RandomizationUtils` | Weighted selection |
| `queue/` | The rest of `PlaybackOrder`, `QueueHandling` | Queue, alternate queue, stack mode, stash, snapshots |
| `library/` | `amp.Database`, `amp.DataAccessLayer`, `FormAddFilesProgress` | Repositories, folder scan, tags, images |
| `import/` | `ApplicationDataBackup`, `MigrateOld` | Old data import, backup and restore |
| `config.rs` | `Settings` | Extends the template's `AppConfig` |

**Libraries**

| Current | New |
|---|---|
| Eto.Forms | React, antd |
| ManagedBass | `rodio`, `symphonia` |
| ATL (tags) | `lofty` |
| EF Core, FluentMigrator, AutoMapper | `sqlx` with embedded migrations |
| FftSharp | `realfft` |
| FuzzierSharp | Dropped: error-tolerant search was off in the user's settings |
| CommandLineParser, process name check | `tauri-plugin-cli`, `tauri-plugin-single-instance` |
| Serilog | `tracing` |
| ResX files | i18next JSON |
| NSIS, AppImage and .app scripts | Tauri bundler and updater |

Removing BASS also removes the bundled native binaries and its separate licensing terms, which restrict commercial use.

**Template points to handle**

- `save_settings` writes the whole config. Keep often-changing values (volume, selected album, column order) in a separate state file, so the volume slider and the preferences dialog can't overwrite each other.
- Every command must be registered in `lib.rs`, and new plugins need permissions in `capabilities/`.
- `csp` is `null`. Set a policy, because the app shows text from file tags.
- The template has no frontend test runner. Add Vitest.

## 3. Audio visualization

### Why the WebView is sufficient

The current visualizer draws 64 bars per channel and updates every 20 ms. The same content needs very little data:

- 2 channels × 64 bands × 1 byte + levels and header ≈ **130 bytes per frame**, about **8 KB/s at 60 fps**.
- Drawing 128 rectangles is a small job for canvas 2D. WebGL is not needed.

The approach fails only if raw PCM audio is streamed to the UI, or if each frame goes through React state. Neither is done here.

### Pipeline

1. A wrapper around the audio source copies samples into a lock-free ring buffer (`rtrb`). The audio thread never allocates, locks or waits.
2. A spectrum thread takes the latest 2048 samples per channel, applies the window function **and then** the FFT. The current code applies its window to the FFT *output*, so the window setting doesn't do what it promises.
3. FFT bins are grouped into 64 logarithmic bands in decibels, with fast attack and slow decay. The current linear bands give most of the width to high frequencies.
4. The frame is sent as bytes through a Tauri `Channel`, not as a JSON event.
5. A canvas component keeps the newest frame in a ref and draws it in `requestAnimationFrame`. Old frames are dropped.

Sending stops when playback is paused, the visualizer is off, or the window is minimized. A configurable delay compensates for the output buffer.

### Alternatives considered

| Option | Verdict |
|---|---|
| **Tauri + canvas, FFT in Rust** | **Chosen.** Fits the template and keeps one audio path. |
| Web Audio `AnalyserNode` | Rejected. Audio would have to play in the WebView, where format support differs by platform. |
| Slint, egui or Iced | Good for drawing, but the template, antd and i18next would be lost, and the dialogs and track list would need more work. |
| Avalonia | The easiest route if you wanted to stay in C#. It doesn't meet the Tauri goal. |
| Native overlay window (wgpu) | Unnecessary complexity for 128 bars. |

### Risk: Linux

WebView2 is only the Windows engine. macOS uses WKWebView and Linux WebKitGTK. Tauri documents [Linux graphics issues](https://v2.tauri.app/develop/debug/linux-graphics/), mostly with NVIDIA drivers, where canvas can silently use a slow path. Phase 0 therefore measures all three platforms. The fallback is 30 fps and fewer bars, not a different UI framework.

## 4. Biased randomization

### What is wrong now

`RandomWeighted` picks a random *value* for each enabled criterion, collects all tracks within ±tolerance of that value, joins these pools and picks one track from the result. I simulated it with 1000 tracks: 900 with rating 500, 40 with 100, 50 with 800 and 10 with 1000. The numbers are the chance of a single track compared to a track with rating 500:

| Setting | Rating 100 | Rating 800 | Rating 1000 |
|---|---|---|---|
| Current, 50 (default, "neutral") | **4.7×** | 7.0× | 16× |
| Current, 80 | 1.0× | 15× | 48× |
| Current, 80, with "skipped" also enabled (20) but no skips yet | 0.9× | 1.2× | 1.2× |

- The neutral setting isn't neutral: badly rated tracks play almost five times as often as average ones, because rare ratings share their chance with fewer tracks.
- Criteria are joined with OR. Enabling a second one can cancel the first.
- The result depends on how the album's ratings are distributed, so the same setting behaves differently in each album.

### New algorithm

Every track belongs to exactly one group. Each group has a share of the random selections, set with a slider. The shares always total 100 %: moving one slider changes the others in proportion.

| Group | Default | Tracks |
|---|---|---|
| High-rated | 45 % | Rating 600 or more |
| Played to the end | 30 % | Finished more often than skipped |
| New | 20 % | Not played or skipped yet |
| Low-rated or skipped | 5 % | Rating 400 or less, or skipped at least as often as finished |

The rating is checked first. The old version counts a skipped track also as played, so finished = played - skipped.

- **Drawing:** first a group by its share, then a track from it. The shares therefore don't depend on how many tracks each group has. In the first group a higher rating raises the chance, and in the first two frequent skipping lowers it.
- **Memory:** the last 100–500 played files (setting, default 100) aren't selected, but at most half of the album. The memory is common to all albums and saved in the database.
- **Empty groups:** if a group has nothing to select now, its share goes to the others in proportion. A group with the share 0 is used only when nothing else is left.
- **Memory limits the shares.** A group with fewer tracks than its share of the memory runs out. Measured with the real library (68 high-rated of 9,389 tracks), high-rated tracks got 45 % with a memory of 100, 33 % with 200 and 14 % with 500. The preferences should show the group sizes and warn about this.
- **Old settings:** only on/off is imported, because the old sliders have no counterpart. *Tolerance* is removed.
- **Speed:** about 0.5 ms for the album of 9,389 tracks.
- **License:** `VPKSoft.RandomizationUtils` has GPL-3 headers while amp# is MIT. A new implementation avoids the question.

### Track names

Names are made with a template in the [Message Templates](https://messagetemplates.org) syntax, for example `{artist} - {album} - ({track:00}) {title}` (the default). The properties are `artist`, `album`, `title`, `track`, `year`, `file` and `folder`. `{track:00}` adds zeros in front, and `{{` and `}}` are braces.

- Separators and brackets around a missing value are left out, so the template needs no conditions.
- Unknown names are shown as text and reported, so the preferences can warn about them.
- A name given by the user is always used as it is, so there is no separate formula for renamed tracks.
- Old formulas aren't imported. Everyone starts with the new default template.

## 5. Existing defects not to port

I found these by reading the code; I did not run the application. Each needs a test in the new version. The ones you want fixed in the .NET version too can be done separately.

| Defect | Location |
|---|---|
| The shuffle button does nothing: it sets `PlaybackManager.Shuffle`, which nothing reads. `PlaybackOrder.Randomizing` is always true. | [FormMain.Events.cs:431](https://github.com/VPKSoft/amp-multi/blob/master/amp.EtoForms/FormMain.Events.cs#L431) |
| Quiet hours over midnight, such as the default 23:00–08:00, never take effect. The day is added when `start < end` instead of `start > end`. | [QuietHourHandler.cs:114](https://github.com/VPKSoft/amp-multi/blob/master/amp.Playback/Classes/QuietHourHandler.cs#L114) |
| When quiet hours end, the volume isn't restored: the handler is only called during quiet hours, and it multiplies by the old volume instead of setting it. | [FormMain.Events.cs:996](https://github.com/VPKSoft/amp-multi/blob/master/amp.EtoForms/FormMain.Events.cs#L996), [QuietHourHandler.cs:190](https://github.com/VPKSoft/amp-multi/blob/master/amp.Playback/Classes/QuietHourHandler.cs#L190) |
| Stack queue: if the part to randomize rounds to 0, the queue isn't advanced, so the same track repeats. With 30 % this happens with 4 or fewer queued tracks. | [PlaybackOrder.cs:529](https://github.com/VPKSoft/amp-multi/blob/master/amp.Playback/PlaybackOrder.cs#L529) |
| Changing the volume or rating of several tracks compares `AlbumTrack.Id` to `AudioTrack.Id`, so changes may not be saved. | [FormMain.Events.cs:850](https://github.com/VPKSoft/amp-multi/blob/master/amp.EtoForms/FormMain.Events.cs#L850), [:897](https://github.com/VPKSoft/amp-multi/blob/master/amp.EtoForms/FormMain.Events.cs#L897) |
| Ctrl+PgUp/PgDn should move tracks to the start or end of the queue according to the help. That code is unreachable after an identical condition. | [FormMain.Events.cs:123](https://github.com/VPKSoft/amp-multi/blob/master/amp.EtoForms/FormMain.Events.cs#L123) |
| Playback retry is inverted: another track is requested only *after* the limit is reached, it is never played, and the counter never resets. | [PlaybackManager.cs:88](https://github.com/VPKSoft/amp-multi/blob/master/amp.Playback/PlaybackManager.cs#L88) |
| A missing `else` creates a FLAC stream and then overwrites it with a generic one, leaking the first. | [PlaybackManager.cs:100](https://github.com/VPKSoft/amp-multi/blob/master/amp.Playback/PlaybackManager.cs#L100) |
| Year search is reversed: `y:>2000` finds tracks *before* 2000. | [AudioTrackFilters.cs:68](https://github.com/VPKSoft/amp-multi/blob/master/amp.EtoForms/ExtensionClasses/AudioTrackFilters.cs#L68) |
| Inserting into the queue renumbers it in list order instead of queue order. | [PlaybackOrder.cs:417](https://github.com/VPKSoft/amp-multi/blob/master/amp.Playback/PlaybackOrder.cs#L417) |
| Quiet hours lower the volume *to* the set percentage, although the setting says *by*. | [QuietHourHandler.cs:171](https://github.com/VPKSoft/amp-multi/blob/master/amp.Playback/Classes/QuietHourHandler.cs#L171) |
| A short name given by the user, such as "ABC", is replaced with the file name. | [TrackDisplayNameGenerate.cs](https://github.com/VPKSoft/amp-multi/blob/master/amp.EtoForms/Utilities/TrackDisplayNameGenerate.cs) |
| The preferences offer `@F` (file name) for track names, but it is shown as text. | [TrackDisplayNameGenerate.cs](https://github.com/VPKSoft/amp-multi/blob/master/amp.EtoForms/Utilities/TrackDisplayNameGenerate.cs) |
| Tag search reads only the text before a second colon. | [AudioTrackFilters.cs](https://github.com/VPKSoft/amp-multi/blob/master/amp.EtoForms/ExtensionClasses/AudioTrackFilters.cs) |
| "Previous" first returns the track that is already playing. | [PlaybackManager.cs](https://github.com/VPKSoft/amp-multi/blob/master/amp.Playback/PlaybackManager.cs) |
| Double-click counts as played by user, Enter doesn't. | [FormMain.Events.cs:249](https://github.com/VPKSoft/amp-multi/blob/master/amp.EtoForms/FormMain.Events.cs#L249) |

## 6. User interface

| Eto.Forms | React |
|---|---|
| `FormMain` | `App.tsx` with toolbar, album selector, track list, player bar, status bar |
| `GridView` | Virtualized list (`@tanstack/react-virtual`) with multi-select, column order and sorting |
| `PositionSlider`, `VolumeSlider`, `RatingSlider` | antd `Slider`, `Rate` or a styled slider |
| `SpectrumVisualizer`, `LevelBar` | `Visualizer` canvas component |
| `FormAlbumImage` (separate window) | Panel inside the main window |
| `FormSettings`, `FormColorSettings`, `FormIconSettings` | `PreferencesPopup` with tabs |
| `FormAlbums`, `FormSavedQueues`, `DialogModifySavedQueue` | antd modals, drag to reorder |
| `FormDialogTrackInfo` | Modal with tag editing and image |
| `FormAddFilesProgress`, `DialogUpdateTagData` | Progress panel with cancel, no blocked window |
| `DialogCheckNewVersion` | The template's updater in `AboutPopup` |

- The keyboard behavior is a main feature and is kept: type to search, `+` and `*` for the queues, F-keys, arrows to seek, Esc to clear. One central key handler is used, and WebView defaults such as F3, F7, Ctrl+P and Ctrl+S are blocked.
- The whole album is sent to the UI once as compact rows without images or lyrics. Changes after that are sent as small updates.
- Search runs in Rust, because it also covers tags and lyrics.
- Components follow the template's layout rules (`let`, `styled`, named exports, required `id`).

## 7. Data migration

The old data is in `%LOCALAPPDATA%\VPKSoft\amp` (Windows) or `~/.local/share/VPKSoft/amp`, with the database in `amp_ef_core.sqlite`.

1. On first start, offer to import if the folder exists. Allow choosing a folder or a backup zip manually.
2. Take a consistent copy with SQLite's backup function and read only the copy. The original is never changed, so the old version keeps working.
3. Check the version: FluentMigrator `VersionInfo` must be 4 and `SoftwareMigrationVersion` 1. For older data, ask the user to start the latest .NET version once.
4. Import albums, tracks, ratings, counters, volumes, names, images, both queues, snapshots and the stash in one transaction.
5. For each `.wma` track, look for a file with the same name in the same folder, with the extension `.m4a`, `.mp3`, `.flac` or `.ogg` (in this order). If one exists, link the track to it, so its rating, counters and queue positions are kept. If the converted file is already in the old database as its own track, combine them: add the counters together, move the album, queue and saved queue places the converted track doesn't have, and keep the converted track's own rating, name and volume if it has them.
6. Import WMA tracks without a converted file as unavailable, and never select them for playback. The import can look for converted files again later.
7. Show a report: imported rows, missing files, relinked and combined WMA tracks and WMA tracks still to convert, with a link to the README instructions. Compare row counts to the source.
8. Convert `settings.json`. Layout, icon and color files are not imported.

**Schema changes**

- Unique index on file path, and on album + track.
- Images in their own table, so track queries stay light.
- Foreign keys with `ON DELETE CASCADE` where suitable.
- `RowVersion` triggers and the `Sequence` table are dropped; there is only one writer.
- Queue positions are renumbered when changed, always 1…n without gaps.

The older pre-EF format (`MigrateOld`) isn't supported directly; the .NET version already converts it.

## 8. Phases

Each phase ends in something that runs. Sizes are relative to each other.

### Phase 0: Prove the risky parts (S)
Create the repository from the template with `npm run init-template`. Build a throwaway version that plays one file and shows the visualizer.

**Continue if:**
- MP3, OGG, FLAC, WAV, M4A/AAC and AIFF files from your own library play and seek. M4A is required: all 60 M4A files in the current library are AAC-LC, which Symphonia supports.
- The visualizer holds 60 fps on Windows and at least 30 fps on Linux and macOS, without audio dropouts while the window is resized.
- Changing or unplugging the output device recovers without a restart.

If `rodio` fails on seeking or device changes, use `cpal` directly. If the formats fail, use BASS behind the same decoder trait.

#### Results, 26 December 2026 (Windows and Linux)

The prototype wasn't published.

| Criterion | Result |
|---|---|
| Visualizer, Windows | **Passed.** 60 fps in a release build, also during constant resizing. 0 frames missed, about 0.3 ms from Rust to the canvas (99 %: 2 ms), no underruns or stalls. Two muted 20-second measurements. |
| Formats and seeking | **Passed.** 12,860 of 12,870 supported files in the library open, decode and seek to the middle. The other 10 are damaged MP3 files that FFmpeg also reports errors for. WAV, AIFF, AAC and ALAC passed with generated files. |
| Output device change | **Passed** after a fix. Tested by hand on Windows: switching the default output, switching back and unplugging the headset's USB receiver. In the first version playback stopped, because the virtual default device couldn't be reopened. |
| Visualizer, Linux | **Passed** on one computer: Ubuntu 26.04, GNOME, NVIDIA graphics, WebKitGTK 2.52.6. Three runs each on Wayland and X11 (Xwayland): 59–60 fps steady and 52–59 fps while resizing, no underruns or stalls counted. Playback was muted, so nobody has listened for dropouts. |
| Linux, other checks | **Not tested:** Intel and AMD graphics, output device changes, and the formats and seeking beyond one MP3. |
| macOS | **Not tested.** |
| Unit tests | **Passed**, 6 of 6 on Windows, 3 of them for the spectrum. An antivirus program first quarantined the test program, so the project folder needed an exception. |

What the real application must take from this:

- **Skip ID3v2 tags before decoding.** Symphonia refused 23 valid MP3 files because of their tags. Tags are read with `lofty` separately.
- **Fall back to coarse seeking.** The accurate seek failed for 5 valid MP3 files.
- **Don't use rodio's `Player::try_seek`.** It waits for the audio callback and can hang if the device is gone. Open a decoder at the right position instead; the same code then handles device changes.
- **Open the actual output device, not cpal's virtual default device.** Follow changes of the default separately, try the other outputs if the default fails, and show the full error with its causes. Why Windows refused the virtual device after the change isn't known; it opened normally in a new process.
- **The visualizer needs its own clock.** rodio decodes in bursts, so following the newest sample would make the bars move in steps.
- **Set `WEBKIT_DISABLE_DMABUF_RENDERER=1` on Linux when the NVIDIA driver is loaded**, in `main()` before any threads start. Otherwise WebKit's web process crashed inside the driver when the application closed (14 of 15 times; 0 of 11 with the variable). WebKit's own MiniBrowser crashes too, so the cause is outside the application. Test again after WebKitGTK or driver updates, and remove the workaround when it isn't needed.
- rodio 0.23 uses Symphonia 0.5.5, not 0.6.
- Unsigned builds can trigger antivirus programs. Plan code signing for the releases in phase 7.

### Phase 1: Domain logic (M)
`selection`, `queue`, `quiet_hours`, `track_name` and `search` as plain Rust with tests, including one for each defect in section 5. Port the existing C# tests for quiet hours and undo/redo.

**Done on 26 December 2026** in `crates/amp_core` (59 tests on Windows). The randomization and track names were rewritten later the same day; see section 4. Eight bugs, most of them from section 5, were put back one at a time and the tests caught each one.

- The playback retry defect in section 5 was tested in phase 3. The FLAC stream defect can't occur, because BASS is not used.
- The rules are ready but not connected to the application yet.
- Quiet hours give a volume factor and never change the user's own volume, so there is nothing to restore.
- Search also accepts ranges, such as `y:>=1990&<2000`. Error-tolerant search was dropped, because it was off in the old settings.
- The undo/redo code is new, because the license of the old one is unknown.

### Phase 2: Database and import (M)
Schema, repositories, importer, backup and restore. **Done when** a copy of your real database imports with matching row counts, and tests cover relinking converted WMA files.

**Done on 26 December 2026** in `crates/amp_library`. 20 tests pass on Windows, and a copy of the real database was imported in 1.7 seconds. A separate script compared every track, album and queue with the old data and found no differences. After WMA combining was added, another one compared the totals and the combined tracks.

| Data | Old | Imported |
|---|---|---|
| Tracks | 13,433 | 13,400 (32 WMA tracks and one file listed twice were combined) |
| Albums, tracks in albums | 10, 25,141 | all, except the places of combined tracks that were in the same album twice |
| Queue, stash | 31, 7 | all |
| Saved queues, their tracks | 14, 223 | all |
| Images | 1 (510 more were empty) | 1 |

- 183 files no longer exist. They are marked as missing and never selected. The state is updated when the files are checked again.
- Of the 34 WMA tracks, 2 now use their converted files and 32 were combined with the converted file's own track. The total play and skip counts are the same as before. WMA files on the disk are never touched.
- 500 without the "rating specified" mark is imported as unrated.
- The old settings are read and converted, but saving them needs the settings of phases 3 and 5.
- Import, backup and restore have no user interface yet. The import dialog belongs to phase 5.
- Restoring checks the backup first and keeps the replaced files with `before-restore` in their names.

### Phase 3: Player (L)
Player actor, history, volumes, retry, skip statistics, quiet hours and queue finish actions. **Done when** a long unattended session runs without errors, including missing and damaged files.

**Done on 26 December 2026** in `crates/amp_player`, connected to the application with `src-tauri/src/player.rs`. 24 tests pass on Windows with a simulated output.

| Check | Result |
|---|---|
| Unattended session, Windows | Two muted sessions on the real output with a copy of the real library, 28 minutes and 1,375 tracks in all, with 50 damaged or missing files added. No gaps in the sound and steady memory use (21 MB, measured in the first session). Most of each track was jumped over. |
| Real application | Playing, album change, seeking, queue, settings, quiet hours and closing worked with commands sent from its window. |
| Not tested | Linux, macOS, and changing the output device with this version (it passed in phase 0). Nobody has listened, because the sessions were muted. |

- A track counts as played when it opens, and as skipped if it is left before 65 %. Tracks played again with "Previous" and "Next" don't change the counters.
- Files that fail are passed. After 20 in a row (setting) the playback stops and all files can be tried again.
- The output is closed after a pause of 30 seconds, so that a paused player doesn't keep the computer awake.
- Jumping near the end can fail in a few MP3 files (3 of 13,217). The track then continues where it was.
- Two MP3 files in the library aren't recognized as music.
- The settings are saved in `config.json`, but the preferences come in phase 5. Volume, album, shuffle and stack mode are in `state.json`.
- The user interface and a simple import came in phase 4.

### Phase 4: Main window (L)
Track list, search, player bar, queues, keyboard shortcuts, album selector, visualizer. **Done when** you can use it as your daily player.

**Merged on 26 December 2026** ([pull request 2](https://github.com/VPKSoft/amp-sharp/pull/2)). Tested on Windows in the real window with an imported copy of the real library, muted.

| Check | Result |
|---|---|
| Import (moved here from phase 5) | 13,432 tracks, 10 albums and 14 saved queues in 1.8 seconds, with a report. The old data didn't change. |
| Largest album (9,389 tracks) | Shown 0.25 seconds after the window starts loading. Changing to it takes about 0.13 seconds. |
| Search | About 12 ms. The first search after changing the album takes about 0.3 to 0.7 seconds, because the file dates are read then. |
| Keys, queues, selection, sliders, rating, renaming, removing, idle mode, Finnish, dark mode | 47 checks passed. |
| Not tested | Linux, macOS, and listening to the sound. |

- The shortcuts are the same as in the old version, and Space also pauses and continues. In the search box, the arrow keys move the cursor, and only the `+` and `*` of the number pad change the queues.
- Clicking the same rating star again removes the rating. The stars have steps of 10 %.
- Track names and the visualizer have settings in `config.json`, and importing sets them. Only the visualizer has a switch in the preferences.
- **Moved to phase 5:** changing the order of the columns, saving the queue (Ctrl+S), saved queues (F3), track information (F4), adding files, and importing again or restoring a backup when the library isn't empty. **Phase 6:** help (F1).

### Phase 5: Dialogs and library tools (L)
Adding files and folders, albums, saved queues, track information and tag writing, metadata update, preferences, album image, command line options.

**Merged on 26 December 2026** ([pull request 3](https://github.com/VPKSoft/amp-sharp/pull/3)). Tested on Windows in the real window, muted, with copies of songs and an imported copy of the real library.

| Check | Result |
|---|---|
| Writing tags to 79 copies of real songs and back | 76 passed, and the decoded sound stayed identical. 3 MP3 files with damaged or unusual tags were refused at some step, also with their sound unchanged. |
| Updating the tags of the whole library | 13,195 of 13,217 files read in 2.7 seconds. 22 can't be read. Cancelling changed nothing. |
| Importing over an existing library | 2 seconds. The replaced library is kept as `library.before-restore.sqlite`. The old data didn't change. |
| Adding, albums, saved queues, images, preferences, backup, restore, column order, command line options, Finnish | Passed. |
| Not tested | Linux, macOS, and listening to the sound. |

- **9,063 of the 13,250 music files are read-only**, so their tags can't be changed before the user removes that attribute. amp# says so and doesn't remove it.
- Writing changes a copy, checks it, and only then replaces the file.
- The preferences warn when a group of tracks is too small to get its share.
- Dropped: error-tolerant search, the `--pid` option, and (still waiting for the decision in section 1) custom icons and colors.

### Phase 6: Localization and help (S)
Convert the roughly 350 Finnish and English strings per language with a script. Drop the `Mac` and `EtoForms` files. Update the MkDocs help and add its screenshots. Add the WMA text from section 11 to the README and the help, also in Finnish, and remove WMA from the list of supported formats.

**Merged on 27 December 2026** ([pull request 4](https://github.com/VPKSoft/amp-sharp/pull/4)).

- **Texts:** all texts already existed in English and Finnish from the earlier phases, so the old strings weren't converted. A test now finds missing, different and unused texts. Error details from Rust are still only in English.
- **Help:** nine new pages in both languages with new screenshots. They are built into amp# (F1), so the separate help package, its folder setting and MkDocs aren't needed. The same pages can be read on GitHub.
- **WMA:** the instructions are in the README and the help. The commands were run as written on copies of a WMA file, and M4A, MP3 and FLAC all worked. fre:ac wasn't tested, so it is only mentioned as an option to try, without steps.
- The screenshots show an invented music library.

### Phase 7: Release (M)
Icons, signing key, updater, installers and a beta next to the .NET version. When it is stable, point the amp-multi README to the new repository.

**Started on 27 December 2026** ([pull request 5](https://github.com/VPKSoft/amp-sharp/pull/5), merged the same day).

- **Installer name:** `amp-sharp`, not `amp#`. The .NET version is registered in Windows as `amp#`, so with the same name the new installer would have offered to remove it, and its uninstaller can delete the old data. The name in the user interface is still amp#.
- **Icon:** a white sharp sign on the green of the old icon.
- **Installers:** NSIS for Windows, deb, rpm and AppImage for Linux, and dmg for Macs with Apple silicon. No MSI.
- **Updater:** it lacked its permission and address. Tested on Windows with a test copy and a throwaway key: installing 0.1.0, refusing a changed file, updating to 0.1.1, restarting and uninstalling. The entry of the .NET version stayed unchanged.
- **Workflows** (as in ScriptNotepadNext): checks on pull requests, a tag when a merged pull request changes the version, and a draft release with installers tested on every system.
- **Signing key:** made by the maintainer, who keeps it. The public key is in the app, and the private key and its password are secrets of the `Release` environment.
- **Done on 27 December 2026:** 0.2.0, the first beta, is [published](https://github.com/VPKSoft/amp-sharp/releases/tag/v0.2.0). The amp and amp-multi repositories are archived and link to amp-sharp.
- **0.2.1** ([pull request 7](https://github.com/VPKSoft/amp-sharp/pull/7)): the missing ideas from the amp-multi issues 6, 36, 136 and 198. Only one running copy, shortcuts for the previous and next track, finding moved files, and changing the tags of several tracks. Issue 197 (compressed packages) was left out, because the Windows installer is only about 7 MB.
- **Open:** a paid code-signing certificate is a separate decision; without one, Windows and macOS warn about the installers.

Phases 1 and 2 don't depend on each other and can be done in parallel after phase 0.

## 9. GitHub Actions

- The new repository must be **public** before workflows are added, so that the runs are free. If it is made private first, the runs use the monthly allowance and may cost money.
- Use only `ubuntu-24.04`, `windows-latest` and `macos-latest`, as the template does.
- Add `cargo test`, `cargo clippy` and Vitest to the template's workflow, and run them on pull requests.

## 10. Risks

| Risk | Handling |
|---|---|
| WMA files don't play | Intended. Only 35 of 12,902 files (0.27 %) in the current library are WMA. README instructions and relinking in the import |
| HE-AAC files don't play | None in the current library, but other users may have them. Show a clear "unsupported format" message |
| Slow canvas on Linux | 52–60 fps with NVIDIA in phase 0; Intel and AMD not measured. Lower frame rate and fewer bars if needed |
| Large albums make the list slow | Virtualized list, compact rows, test with 50 000 generated tracks |
| Tag writing damages files | Write to a temporary copy, verify it, then replace the original |
| The new randomization feels different | Expected. Strength setting and preview in preferences |
| Scope grows | New features wait until phase 7 is done |

**Not in the first version:** mobile, streaming, equalizer, gapless playback and crossfade, media keys. Media keys (`souvlaki`) would be the first addition.

## 11. README text: converting WMA files

**Tool choice:** [FFmpeg](https://ffmpeg.org) is the main tool: free, open source, available for all three platforms and easy to run for a whole folder. [fre:ac](https://www.freac.org) is the alternative for users who want a graphical application. Neither is bundled with amp#.

I tested the script below in Windows PowerShell with copies of two WMA files from the library: all three formats converted, and duration, title, artist, album and track number were kept. The M4A conversion was then run on all 35 WMA files in the library: 34 converted directly, and one made FFmpeg hang until it was converted through WAV, so the text includes that workaround. fre:ac's WMA support is from its documentation and reviews and must be tested before the README is published.

The text to add to the new application's README:

---

### Converting WMA files

amp# doesn't play WMA files. Convert them to M4A, MP3 or FLAC with a free tool.

| Format | When to use it |
|---|---|
| **M4A** (recommended) | Small files, good quality |
| MP3 | Best compatibility with other devices |
| FLAC | No further quality loss, but files are about 4–5 times larger than the WMA |

Converting never improves the quality. M4A and MP3 lose a little more of it, which is usually not audible at 256 kb/s.

**Upgrading from the .NET version of amp#?** Convert the files *before* importing your old data. Keep the converted files in the same folders with the same names. The import then keeps their ratings and play counts.

#### With FFmpeg

1. Install FFmpeg:
   - Windows: `winget install --id Gyan.FFmpeg --exact`, then open a new PowerShell window
   - macOS: `brew install ffmpeg`
   - Debian and Ubuntu: `sudo apt install ffmpeg`
2. Convert one file:

   ```
   ffmpeg -i "song.wma" -map 0:a:0 -map_metadata 0 -c:a aac -b:a 256k "song.m4a"
   ```

To convert a folder and its subfolders on Windows, change the first two lines and run this in PowerShell:

```powershell
$folder = "C:\Music"
$format = "m4a"   # m4a, mp3 or flac

$codec = @{
    m4a  = "-c:a", "aac", "-b:a", "256k"
    mp3  = "-af", "aresample=async=1", "-c:a", "libmp3lame", "-b:a", "256k"
    flac = "-c:a", "flac", "-sample_fmt", "s16"
}[$format]

Get-ChildItem -LiteralPath $folder -Recurse -File -Filter *.wma | ForEach-Object {
    $target = [IO.Path]::ChangeExtension($_.FullName, $format)
    if (Test-Path -LiteralPath $target) { "Skipped, already exists: $target"; return }
    ffmpeg -nostdin -v error -i $_.FullName -map 0:a:0 -map_metadata 0 @codec $target
    if ($LASTEXITCODE -eq 0) { "Converted: $target" } else { "FAILED: $($_.FullName)" }
}
```

The new files are created next to the originals. Existing files are never overwritten and the WMA files are not deleted. If a file fails, delete the incomplete new file before trying again.

A song normally takes a few seconds. If FFmpeg seems stuck on one, press Ctrl+C, delete the incomplete new file and convert that song through a WAV file:

```
ffmpeg -i "song.wma" -map 0:a:0 -c:a pcm_s16le "temp.wav"
ffmpeg -i "temp.wav" -i "song.wma" -map 0:a:0 -map_metadata 1 -c:a aac -b:a 256k "song.m4a"
```

Then delete `temp.wav` and run the script again for the remaining files.

#### With fre:ac (graphical)

1. Install [fre:ac](https://www.freac.org). On Windows: `winget install --id enzo1982.freac --exact`.
2. Add the WMA files to the list.
3. Select an AAC/M4A, MP3 or FLAC encoder, and set the output to the same folder and file name as the original.
4. Start the conversion.

#### Afterwards

Listen to a few of the new files and check their tags before you delete any WMA files. Embedded cover images aren't copied by the FFmpeg commands above. Copy-protected (DRM) WMA files can't be converted this way.

---
