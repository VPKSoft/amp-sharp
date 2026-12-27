# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

A Tauri v2 app (desktop and mobile): React 19 + Vite + TypeScript + antd 6 + styled-components + i18next frontend in `src/`, Rust/Tokio backend in `src-tauri/`.

## Commands

- `npm run tauri dev`: run the app (starts Vite on port 1420 itself). Stop it by closing the window or with Ctrl+C; killing the Tauri CLI process orphans Vite and the next start fails with "Found another Vite dev process for this project". `npm run stop-dev` cleans that up.
- `npm run build`: type check (`tsc`) and build the frontend into `dist/`. `npx tsc --noEmit` only type checks.
- `npm run lint` / `npm run lint-fix`: Biome lint, format and import sorting.
- `npm test`: the frontend tests (Vitest). `cargo test --workspace`: the Rust tests.
- `npm run test-release`: release build without installers (no signing key needed). `npm run release` also bundles; it doesn't sign, so it needs no key.
- `./run-ci-checks.ps1 -SkipInstall -NoBundle`: run the CI workflow steps locally. `checks.yml` runs the checks on pull requests, on every system. It skips pull requests that change only files listed in its `paths-ignore`, such as `docs/`.
- Single Rust test: `cargo test -p amp --lib relaunch::tests::watcher_arguments_are_read`.

If `npm run lint` fails with "Found a nested root configuration", a git worktree under `.claude/worktrees/` has its own `biome.json`. Use `npx biome check src` (or `npx biome check --write src`) instead; don't run the `biome migrate` it suggests.

## Architecture

### Playback rules

`crates/amp_core` has the rules of the player: random selection, play order, queue, quiet hours, track names, search and play history. It must not depend on Tauri, audio or the database; pass in the time and the random generator instead. Keep new rules there with tests, and run them with `cargo test -p amp_core`. The shares of the random selection must always total 100, and track names use the Message Templates syntax.

### Library

`crates/amp_library` has the SQLite database (`sqlx`), backup and restore, and the import of the data of the .NET version (amp-multi). It must not depend on Tauri or audio. Change the schema only by adding a file to `migrations/`; never edit a migration that has been released. The import must never write to the old data.

- `tags.rs` reads and writes the tags in the files. Writing changes a copy in the same folder, checks it and then replaces the file. Keep these checks: the files are the user's music. Read-only files are refused, never unprotected.
- `scan.rs` has the slow tasks (adding music, updating tags, copying a queue). They report their progress and can be cancelled; a cancelled task changes nothing in the library.
- After changing `tags.rs`, run `cargo run --release -p amp_player --example tag_check -- <folder with copies of music>`. It changes the files, so never give it originals.

### Player

`crates/amp_player` plays the music. It must not depend on Tauri.

- `player.rs` is the logic. It runs as one task, gets `Command`s and publishes `State`, the position and `Notice`s. It plays through the `Audio` trait, so `tests/player.rs` tests it with a simulated output.
- `engine.rs` is the real output (rodio) on its own thread. Don't use `rodio::Player::try_seek` (it can hang when the device is gone) or cpal's virtual default device (it can't be opened again after the default changes).
- `src-tauri/src/player.rs` connects it to the frontend: the commands `player_command` and `player_state`, and the events `player-state`, `player-position` and `player-notice`. A command returns before it has taken effect, so show the state from the events.
- Often changing values (volume, album, shuffle, stack mode) are in `state.json`, not in the settings.
- `cargo run --release -p amp_player --example session -- <copy of library.sqlite> <album id> <minutes>` plays unattended and muted. It changes the counters, so use a copy.

### Main window

`MainPage.tsx` owns the search, the selection, the shown queue and the keys. The other parts (`PlayerBar`, `TrackList`, `Visualizer`, `StatusBar`) get their data from it.

- `src/utilities/Keyboard.ts` decides what each key does, and `MainPage` has the only key listener. Add shortcuts there with a test, not to components. The shortcuts are the same as in the old version.
- Buttons and sliders give the focus back to the track list, so that the keys always work there.
- `src-tauri/src/library.rs` has the commands for the library. All tracks of an album are sent once as small rows, so don't add images, lyrics or tags to `TrackRow`. The search runs in Rust.
- After changing the library, call `library::changed`: it empties the search cache and sends `library-changed`. If the change affects playback, also send `Command::Reload`.
- The playback position changes four times a second, so only `PlayerBar` listens to it. The frames of the visualizer (`crates/amp_player/src/spectrum.rs`) go directly to the canvas.
- The dialogs are in `src/components/popups/`. `MainPage` shows them from its `dialog` state, and the menu runs its `runAction` through `MainPageControls`. While a dialog is open, `popupOpen` must be true, so that the keys don't reach the list.
- `src-tauri/src/tools.rs` has the slow tasks, backup and restore. Only one task runs at a time. Show the progress with `useTask` and `TaskStatus`.
- Restoring or importing replaces the whole library: `replace_library` stops the player, changes the files and starts it again with `player-restarted`. The previous library stays as `library.before-restore.sqlite`.
- Dragging uses `@dnd-kit`. The drag and drop of HTML5 doesn't work in Tauri on Windows.
- `src/utilities/Shares.ts` must work like `Shares::set` in `amp_core`.
- To test with real data without touching the user's library, build with another identifier: `npx tauri build --no-bundle --config '{"identifier":"net.vpksoft.amp.test"}'`.

### Command line

`src-tauri/src/command_line.rs` reads the options (`--backup`, `--restore`, `--help`, `--version`) before Tauri starts. The problems of the backup and restore are shown in the window (`startup_problems`).

### Settings

Settings live in one `config.json` in the app config directory, accessed only through the `load_settings` / `save_settings` commands. Don't cache them in local storage (an earlier cache shadowed the file).

Adding a setting touches all of these:
- `AppConfig` in `src-tauri/src/config.rs`: the field and `Default`. `#[serde(default)]` lets older config files load.
- The `Settings` type and `defaultSettings` in `src/utilities/app/Settings.ts`. Names are snake_case on both sides and the defaults must match the Rust ones.
- `PreferencesPopup.tsx` for the UI, and `src/localization/*/` for its label.

Load failures don't reject: the backend returns defaults with `error` / `error_message` set, and `useSettings` reports the error and continues with the defaults. These two fields are never persisted.

`App.tsx` owns the settings and applies locale, theme and window state from them. The preferences popup previews dark mode immediately; closing it reloads the settings from the file to undo an unsaved preview.

### Backend

- `lib.rs` has two separate `tauri::Builder` chains, mobile and desktop (only desktop has the window-state plugin). Register commands and plugins in both.
- Using a new plugin API or window function from the frontend also needs a permission in `src-tauri/capabilities/` (`default.json` or `plugins/<name>/`).

### Window handling

The native title bar is disabled (`decorations: false`); `WindowTitle.tsx` draws it on desktop.

- Its close button calls `destroy()`, which skips the close-requested event, so `App.tsx` saves the window state in `onClose` first.
- Never listen to `WINDOW_CLOSE_REQUESTED` in JavaScript: it makes Tauri block native closing (Alt+F4, taskbar).
- The window-state plugin's automatic restore is off (`skip_initial_state`); the frontend restores once at startup if `save_window_state` is set.

### Updater

`useTauriUpdater` (used by `AboutPopup`) checks, downloads, then installs as separate steps. On Windows, installing exits the app immediately, so nothing after `update.install()` runs. Instead, `schedule_relaunch_after_update` starts a copy of the executable from the temp directory in watcher mode, which waits for the installer and starts the new version (`src-tauri/src/relaunch.rs`). `main.rs` must therefore check `run_watcher_if_requested()` before starting Tauri. Other platforms relaunch from the frontend.

### Versions

The program has one [semantic version](https://semver.org), changed only with `npm run new-version` (`scripts/version.mjs`, with the logic in `scripts/semver.mjs` and tests in `scripts/Version.test.mjs`).

- `package.json` has it. `tauri.conf.json` reads it from there, the crates inherit `[workspace.package] version` from `Cargo.toml`, and the script copies it to `Cargo.toml`, `package-lock.json` and `Cargo.lock`. `npm run version-check` runs on every pull request.
- A pull request that changes what the program does for its users also raises the version: `patch` for fixes, `minor` for new features, `major` for incompatible changes (`minor` before 1.0.0). Add the change under "Unreleased" in `CHANGELOG.md` first; the script moves it under the new version.
- Changes that users wouldn't notice keep the version and add nothing to `CHANGELOG.md`: documentation, tests, workflows and refactoring.
- A tag is `v` and the version, such as `v1.0.0-beta.1`. The workflow makes it; don't tag by hand.

### Releases

- The installers use the name `amp-sharp` (`productName`), not `amp#`. The .NET version is registered in Windows as `amp#`, so the same name would make the installer offer to remove it, and its uninstaller can delete the user's old data. Never change `productName` or `identifier` after the first release. In the user interface the name is `appTitle`, "amp#".
- Merging a pull request that changes the version starts a release: `version-tag.yml` tags it, and `release.yml` builds, signs, tests and makes a draft release. Installed copies see the update only after someone publishes the draft. Pre-releases such as `1.0.0-beta.1` aren't offered as updates.
- `tauri.signed.conf.json` turns on signing in the workflow. Never read, print or commit the private key or its password.
- `scripts/test-installer.mjs` installs and removes the program and deletes its data, so it is only for the clean machines of CI. It refuses to run where amp# has been used.
- The icon is `src-tauri/icons/icon.svg`, with copies in `src/img/LogoOnly.svg` and `src/img/app-icon.svg`. After changing it, run `npx tauri icon src-tauri/icons/icon.svg`, delete the `android`, `ios` and `64x64.png` it makes, and take the help's screenshots again.

### Menu and toolbar

`MenuItems.tsx` (menu) and `ToolbarItems.tsx` (toolbar) define the items. Both use the `MenuKeys` type, and their clicks all go to the `onMenuItemClick` switch in `App.tsx`. On mobile the menu is shown in a drawer.

### Help

The help is Markdown in `help/en` and `help/fi`. It is built into the app (`src/utilities/app/Help.ts`, `HelpPopup.tsx`) and can also be read on GitHub, so links must be plain file names such as `queues.md`.

- When a feature, a menu text or a shortcut changes, update both languages. A new page also goes to `helpPages`. The tests check the pages, links and images.
- The instructions for converting WMA files are in `README.md` and in `convert-wma.md` of both languages. A test checks that the commands are the same, so change all three.
- Take the screenshots from an invented library, never from the user's own, because the repository is public. The window is 900 × 720. Leave out personal paths and device names.

### Localization

- Strings are in `src/localization/{en,fi}/{ui,messages,settings}.json`. Add each key to both languages. `useTranslate` searches all three files without a namespace prefix, so keys must be unique across them; valid keys are typed from the English files. `Localization.test.ts` also finds missing and unused keys.
- A new language or file must be registered in `Localization.ts` (`localizationResources`, and `currentLocales` for languages).
- Backend localization is optional and not set up; `src/localization/rust_i18n_transform` (a separate npm package) converts the JSON files for the `rust-i18n` crate.

### Theming

`AntdThemeContext` switches the antd algorithm. Colors outside antd's reach (body and root background, the scrollbar CSS variables used by `styles.css`) are set from the theme tokens in `updateBackround`.

## Conventions

- Biome enforces PascalCase file names in `src/`, including hooks (`UseTauriUpdater.tsx`).
- `tsconfig.json` uses the classic JSX runtime (`"jsx": "react"`), so every TSX file must import React.
- App name, copyright and URLs shown in the UI come from `src/utilities/app/AppInfo.ts`.

### React components

Every component file in `src/` has the same layout, in this order:

1. The imports.
2. The props type, named after the component: `type AboutPopupProps = { ... } & CommonProps;`.
3. The component: `let AboutPopup = ({ className, id, ... }: AboutPopupProps) => { ... };`.
4. Its styles, assigned to the same name: ``AboutPopup = styled(AboutPopup)`...`;``.
5. Everything else: other types, constants and helper functions.
6. The exports, last: `export { AboutPopup };` (and `export type { ... };` for types other files import).

- Declare the component with `let` only because it is reassigned with `styled`; a component that isn't styled or otherwise reassigned (such as `AntdThemeProvider`) uses `const`. Generic components (`let AppToolbar = <T,>(...) => ...`) work the same way.
- The helpers in part 5 are declared after the component, so a styled template must not read them when the module loads (`${HEIGHT}px` throws a "Cannot access before initialization" error). Wrap such a value in a function (`${() => HEIGHT}px`). Interpolations that take the props (`${p => ...}`) and default parameter values are read later and are fine.
- Use a literal class name (`classNames("AboutPopup", className)`), not `AboutPopup.name`, which is the styled component's after the reassignment.
- Only named exports, and no aliases: no `export default`, no `export { A as B }`, no `import { A as B }`, no `export { default as X } from "./x.svg"` (import the default and export it by name). Give things the name they are used by instead (`const useAntdToken = theme.useToken;`). Import named members instead of namespaces, except `import * as React from "react"`, which the classic JSX runtime needs.
- `CommonProps` (`src/components/Types.ts`) has a required `id`, so every component gets a kebab-case id where it is used (`id="about-popup"`). The component puts it on its root element, and derives the ids of inner or repeated elements from it (`` `${id}-button-${index}` ``), so ids stay unique in the page.
- An element with more than one prop has each prop on its own line. Biome's formatter does this (`"attributePosition": "multiline"` in `biome.json`), so `npm run lint-fix` fixes it and `npm run lint` reports it. Don't add empty `//` comments to force line breaks.
