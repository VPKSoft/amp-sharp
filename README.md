# amp#

A music player for large local music collections on Windows, Linux and macOS.

![The main window](help/en/images/main-window.png)

The name is read "amp sharp". In music, a sharp (♯) raises the pitch of a note by one semitone. The `#` originally referred to C#, the language of the [previous version](https://github.com/VPKSoft/amp-multi).

**amp# is still being developed, and there are no installers yet.** Until then, build it from the source or use the previous version.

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
- `npm run release` makes a release build with installers.

## License

[MIT](LICENSE)
