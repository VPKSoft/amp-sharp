# Changes

amp# follows [semantic versioning](https://semver.org): a new major version may change or remove what earlier ones had, a minor version adds features, and a patch fixes bugs. Before 1.0.0, a minor version may also change or remove things. `npm run new-version` moves the changes under "Unreleased" to a new version.

## Unreleased

## 0.2.1 - 2026-12-27

- Ctrl+← and Ctrl+→ play the previous and next track.
- **Tools → Find moved files…** finds music that was moved to another folder. The tracks keep their ratings, play counts and queues.
- With several tracks selected, F4 changes the tags in all of their files at once.
- The tags of the playing file can be changed on Windows.
- Only one amp# can be open at a time. Two could overwrite each other's changes.
- The logo in the About window opens the project's page. The earlier website is gone.

## 0.2.0 - 2026-12-27

- The first beta of the new amp#. It replaces the .NET version (1.0.5) and can be installed at the same time with it. **File → Import from the previous version…** copies the albums, ratings, queues and settings without changing the old data.
- Runs on Windows, Linux and macOS, in English and Finnish.
- A new shuffle with shares for high-rated, finished, new, and low-rated or skipped tracks. It doesn't repeat the last tracks.
- Track names are formed with a pattern such as `{artist} - {title}`.
- WMA files aren't supported any more. The help tells how to convert them.
