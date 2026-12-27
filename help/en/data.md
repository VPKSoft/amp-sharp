# Your data

amp# never changes your music files, except when you save tags on the **File** tab of the [track information](track-information.md).

## Backup

**File → Back up…** saves the albums, ratings, queues, chosen images and settings to one zip file. The music files aren't in it.

**File → Restore a backup…** replaces the current library and settings with those in the backup. A copy of the replaced library is kept in the folder below as `library.before-restore.sqlite`, until you restore or import again.

## Importing from the previous version

**File → Import from the previous version…** finds the data of the previous amp# if it was used on the same computer. You can also choose a backup or a folder. The old data isn't changed, so you can still use the previous version.

The import replaces everything in the current library. It shows which music files are missing. If you have WMA files, [convert them](convert-wma.md) before importing.

## Where the data is

| System | Folder |
|---|---|
| Windows | `%APPDATA%\net.vpksoft.amp` |
| Linux | `~/.local/share/net.vpksoft.amp` and `~/.config/net.vpksoft.amp` |
| macOS | `~/Library/Application Support/net.vpksoft.amp` |

Close amp# before you copy or change these files yourself.

## Updating

**Help → About** tells if there is a new version. **Update** downloads it, and **Install and restart** takes it into use. Your library and settings are kept.

## Internet

amp# uses the internet only when you open **Help → About**, which looks for a new version. This help and everything else works without it.

## Command line

| Option | What it does |
|---|---|
| `-b`, `--backup <file>` | Backs up to a zip file and starts amp# |
| `-r`, `--restore <file>` | Restores a backup and starts amp# |
| `-h`, `--help` | Shows the options |
| `-V`, `--version` | Shows the version |

Only one amp# can be open at a time, because two would change the same data. Starting it again shows the open window. `--backup` works also then, but `--restore` doesn't: close amp# first, or use the menu.
