# amp#

A music player for large local music collections on Windows, Linux and macOS.

![The main window](help/en/images/main-window.png)

The name is read "amp sharp". In music, a sharp (♯) raises the pitch of a note by one semitone. The `#` originally referred to C#, the language of the [previous version](https://github.com/VPKSoft/amp-multi).

**amp# is in beta.** You can install it at the same time with the previous version. They keep their data in different places.

## Installing

The installers of the published versions are on the [releases page](https://github.com/VPKSoft/amp-sharp/releases).

| System | File | Notes |
|---|---|---|
| Windows | `amp-sharp_…_x64-setup.exe` | Installs for the current user. If SmartScreen warns about the file, choose **More info → Run anyway**. |
| Debian, Ubuntu | `amp-sharp_…_amd64.deb` | `sudo apt install ./amp-sharp_…_amd64.deb` |
| Fedora, openSUSE | `amp-sharp-…x86_64.rpm` | |
| Other Linux | `amp-sharp_…_amd64.AppImage` | Allow running the file as a program first. |
| macOS (Apple silicon) | `amp-sharp_…_aarch64.dmg` | After the first try to open it, choose **System Settings → Privacy & Security → Open Anyway**. |

Windows and macOS warn because the installers don't have a paid code-signing certificate. The updates that amp# installs itself (**Help → About**) are signed with its own key and checked.

## Features

- Albums with thousands of tracks, and a search that finds them while you type
- A shuffle that favours the tracks you like. You decide how much with four sliders.
- Queues that can be saved, stashed and prepared while another one is playing
- Editing of tags, ratings, and a volume for each track
- Cover images, an audio visualizer, quiet hours and a dark mode
- Works with the keyboard only
- Imports the albums, ratings, queues and settings of the previous version
- English and Finnish

It plays MP3, Ogg Vorbis, FLAC, AAC (M4A), WAV and AIFF files.

## Help

Press F1 in the application, or read the help here [in English](help/en/index.md) or [in Finnish](help/fi/index.md).

## Converting WMA files

amp# doesn't play WMA files. Convert them to M4A, MP3 or FLAC with a free tool.

| Format | When to use it |
|---|---|
| **M4A** (recommended) | Small files, good quality |
| MP3 | Best compatibility with other devices |
| FLAC | No further quality loss, but files are about 4–5 times larger than the WMA |

Converting never improves the quality. M4A and MP3 lose a little more of it, which is usually not audible at 256 kb/s.

**Upgrading from the .NET version of amp#?** Convert the files *before* importing your old data. Keep the converted files in the same folders with the same names. The import then keeps their ratings and play counts.

### With FFmpeg

1. Install FFmpeg:
   - Windows: `winget install --id Gyan.FFmpeg --exact`, then open a new PowerShell window
   - macOS: `brew install ffmpeg`
   - Debian and Ubuntu: `sudo apt install ffmpeg`
2. Convert one file with this command:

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

### Other programs

[fre:ac](https://www.freac.org) is a free converter with a graphical user interface, and WMA is on its list of supported formats. Try it with one song first, and save the converted files in the same folders with the same names.

### Afterwards

Listen to a few of the new files and check their tags before you delete any WMA files. Embedded cover images aren't copied by the FFmpeg commands above. Copy-protected (DRM) WMA files can't be converted this way.

## Development

You need [Node.js](https://nodejs.org), [Rust](https://rustup.rs) and the [prerequisites of Tauri](https://tauri.app/start/prerequisites/).

- `npm install` installs the dependencies.
- `npm run tauri dev` runs the application. Stop it by closing the window or with Ctrl+C.
- `npm run stop-dev` stops a Vite dev server left running.
- `npm test` and `cargo test --workspace` run the tests.
- `npm run lint` checks the code; `npm run lint-fix` fixes what it can.
- `npm run test-release` makes a release build without installers.
- `npm run release` makes a release build with installers, in `target/release/bundle`.

### Versions

amp# follows [semantic versioning](https://semver.org):

| Change | Command | Example |
|---|---|---|
| Fixes only | `npm run new-version -- patch` | 0.2.0 → 0.2.1 |
| New features | `npm run new-version -- minor` | 0.2.1 → 0.3.0 |
| Something is removed or works in an incompatible way, such as a library that an earlier version can't open | `npm run new-version -- major` | 1.3.0 → 2.0.0 |
| The next pre-release | `npm run new-version -- prerelease` | 1.0.0 → 1.0.1-beta.0 |

Before 1.0.0 the program is in beta, and also incompatible changes raise only the minor version. The command changes the version everywhere, and `npm run version-check` checks that it is the same everywhere. Pre-releases aren't offered as updates.

### Releasing

1. Write the changes under "Unreleased" in [CHANGELOG.md](CHANGELOG.md).
2. Raise the version as described above, and merge the change to `main` with a pull request.
3. A workflow then tags the version, builds and tests the installers on every system, and makes a **draft** release.
4. Publish the draft on GitHub. After that, installed copies find the update.

The workflow needs the secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` in the `Release` environment. Their public key is `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`. Keep a copy of the key and its password: without them, installed copies can't be updated any more.

## License

[MIT](LICENSE)
