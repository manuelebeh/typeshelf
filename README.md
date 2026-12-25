# Typeshelf

[![CI](https://github.com/manuelebeh/typeshelf/actions/workflows/ci.yml/badge.svg)](https://github.com/manuelebeh/typeshelf/actions/workflows/ci.yml)

A cross-platform font manager (macOS, Windows, Linux) built with Tauri 2. Everything runs locally, with no account and no telemetry.

## Screenshots

Typeshelf follows the light or dark appearance you pick in Settings.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/library-dark.png"><img src="docs/screenshots/library-light.png" alt="The library as a grid, with the sidebar of statuses, classifications and collections" width="49%"></picture>
<picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/details-dark.png"><img src="docs/screenshots/details-light.png" alt="The details panel of a variable family: specimen, styles, glyphs, languages, OpenType and axes" width="49%"></picture>
<picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/google-fonts-dark.png"><img src="docs/screenshots/google-fonts-light.png" alt="The Google Fonts catalog, with live previews and an Install button" width="49%"></picture>
<picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/settings-dark.png"><img src="docs/screenshots/settings-light.png" alt="The settings dialog with appearance, language and layout options" width="49%"></picture>

## Features

- **Library**: import files or folders (`.ttf`, `.otf`, `.ttc`, `.otc`) with the button or by drag and drop. A font is recognised by its PostScript name: importing the same version again changes nothing, and fonts can optionally be copied into the library.
- **Several versions**: importing another version number of a font keeps it beside the first, which stays the default. The Info tab lists them, to make another one the default or remove one. Only one version of a font is active at a time, and the design-app plugins activate the one a document was made with. A version whose number cannot be read counts as a duplicate.
- **Formats and web fonts**: Settings › Library sets a preferred format (any, OpenType `.otf` or TrueType `.ttf`). When a font exists in several formats at the same version, the preferred one is imported first and activated first, from the app and by the plugins (a copy already active stays). "Block web fonts" (on by default) refuses fonts found in browser caches and profiles (Chrome, Firefox, Safari, Edge, Brave…), in web-font folders or named as web fonts, on import, dropped folders and activation, and says so. Web fonts (`.woff`, `.woff2`) are unpacked into plain `.ttf` or `.otf` files when blocking is off; with blocking on they are refused like any other web font. WOFF2 collections and EOT are not read.
- **Several libraries**: a library is one `Name.typeshelf` package holding its fonts and its history of changes, so it can be backed up or moved as a whole. Create, open (double-click or the sidebar), switch and move libraries. Fonts stay active when you switch, and the design-app plugins search every known library. A font whose file is not on this computer is shown dimmed.
- **Shared libraries**: put a library in iCloud Drive, Dropbox, Google Drive, OneDrive, Box, pCloud, MEGA, Nextcloud, Proton Drive, Tresorit or on a network drive and open it on several computers, with no server or account. Each computer writes its own journal and Typeshelf merges them; the latest change wins, and deleting wins over editing. Imported fonts are always copied into a shared library, activation stays per computer, and a library can be opened view-only. The sidebar shows where the library lives and who changed it last. Typeshelf relies on your sync service to move the files and cannot tell whether your changes have been uploaded.
- **Activation**: permanent, or temporary (until the app quits), per family or per collection. Activating some styles of a `.ttc`/`.otc` collection turns on only those: each one is written as a standalone font in the data folder (`collection-faces`) and that file is activated. When every style of the collection is asked for, the collection file itself is activated.
- **Moved, renamed or deleted files**: a font file that is deleted in the Finder loses its activation. One that is moved or renamed is found again when it is near its old place (up to two folders away, or in Desktop, Downloads or Documents) and holds the same font, face and version; the library font then follows it, with its favourite flag, collections and tags, and is activated again as before. Other versions of a font are followed too. Active files are checked every few seconds, the whole library about once a minute and when the window gets focus. View-only libraries, system fonts, fonts kept on another computer and the files of a shared library are left alone, and a file with several candidates is not guessed. On Windows, a font deleted while active stays usable in the apps that already loaded it until they quit.
- **Preview**: every family shown with an adjustable text and size (8 to 200 pt, by slider or by typing it), ready-made texts (font name, pangram, alphabets, figures, spacing test, paragraph), a button to wrap the text over three lines, search, and automatic classification (sans serif, serif, slab, mono, script, display, symbols). The text, the size and the wrapping are remembered.
- **System fonts**: every font installed on the OS (system and user folders) appears in "All fonts" and stays active. Favoriting, tagging or filing one in a collection records it in the library by reference, and the file does not move.
- **Google Fonts**: the public catalog (about 1,900 open families) in the "Online" section, with live previews, filters by category, variable and italic, search by name or designer, and sorting by popularity. "Install" downloads every style as TrueType into the library (`Google Fonts` folder) and activates it, so it then works offline like any other font. The catalog is cached for a week, and Chinese, Japanese and Korean fonts are hidden by default (Settings › Google Fonts). No key or account is needed, and previews are loaded from Google's servers.
- **Design-app plugins**: a Typeshelf panel for Photoshop and Premiere Pro (UXP), Illustrator, After Effects, InDesign and InCopy (CEP), a Sketch plugin and a Figma plugin list the fonts of the document and activate the missing ones as soon as it opens (library first, then Google Fonts), in the version the document was made with when the application tells it; Typeshelf shows a card of what is activated, missing or different, and can activate from it. The fonts a document turned on by itself are listed in the *Auto-activated* set of the sidebar until they are turned off. An option in Settings › Plugins makes Typeshelf ask first instead of activating on its own when a document opens; another turns on the whole family of a library font when a document asks for one of its styles. Settings › Plugins installs, updates and removes them in one click (macOS and Windows). They talk to a local API (127.0.0.1:47391, closed to web pages) that can be turned off in the same place. Details: [plugins/README.md](plugins/README.md).
- **Apply a font, preview it in your design** (Photoshop, Illustrator, After Effects, InDesign, InCopy and Sketch): right-click a family or a style to apply it to the selected text, which activates it first. "Preview in your design" shows that text in every family, with its style (spacing, leading, OpenType, outline, shadow…), on its artboard, around it or alone, and marks the current one; the document only changes when you apply.
- **Hover to browse styles**: rest the pointer on a family with several styles and its preview steps through them, with the style name on a card. It stops when you leave or scroll.
- **Filters and sorting**: state (active, temporary, inactive), source (system, imported), classification, variable, monospace, italic, weight, width and OpenType features (a style must meet both the weight and the width; a variable font counts with its default instance); sort by name, date added or number of styles.
- **Smart sets**: save the current view, search and filters under a name. The set sits in the sidebar, updates itself as the library changes, and its fonts can be activated at once.
- **Several families at once**: ⌘ or Ctrl click adds a family to the selection, Shift click or Shift and the arrows select a range, ⌘ or Ctrl A selects them all and Esc lets go. The details then list the families and activate, tag or favorite them together. The right-click menu, the switch on a card and a drag onto a collection or a tag act on all of them.
- **Compare styles**: select two to six families and choose Compare (in the details or the right-click menu). The same text is set in each style on one baseline, side by side or overlaid, with guides for the baseline, x-height, capitals, ascender and descender, and a table of their measures. The style of each family can be changed in place, and the preview field sets the text.
- **Grid or table**: the table shows the format and the date, and expands family by family.
- **Large libraries**: only the fonts on screen are drawn, font files are read in parallel, and installed fonts that did not change are not read again at launch.
- **Insights**: fonts present in several files (library and OS folders), and conflicts, where several copies are active at once. Versions a library keeps on purpose are not counted as extra copies, and no rule selects them. Tick the extra copies by hand or by rule (inactive, named like copies, older version, smaller file) and move them to the Trash. Only the library, imported files and the user's font folder can be removed, a rule always leaves one copy of each font, and a library entry keeps its favorite, tags and collections when another copy remains.
- **Details**: specimen (several sizes, on a light or colored background), styles and size cascade, glyphs by category with search (character or U+XXXX), supported languages (26, checked against the cmap table), OpenType features you can toggle, sliders for variable axes with buttons for the font's named instances (Bold Condensed...), and file information.
- **Collections and favorites**: drag a family onto a collection, or right-click. A first launch offers collections and tags you can delete: Projects, Brand identity, Web & screens, To try, plus the smart tags Variable, Monospace and Script & calligraphy.
- **Nested collections and tags**: a collection or a tag can hold others. Right-click › New subcollection (or New subtag), or drag one onto another of its kind (onto the section heading to bring it back to the top), or use “Move to”. A collection or a tag shows its own fonts and those of the ones inside it, and activating it activates them all; the chips on a card only show the tags set on the family itself. Deleting one lifts what it held up a level, and “Remove from this collection” only appears for fonts put in that collection itself. Libraries that use this open read-only in an earlier version.
- **Several sidebar items at once**: ⌘ or Ctrl click ticks collections, tags or smart sets (one kind at a time), Shift click ticks a range. The list shows the fonts of all of them, right-click offers activate, move and delete for the whole selection, and dragging one of them moves them all. Esc unticks.
- **Color tags**: manual ones (drag a family onto the tag, right-click, or "＋ Tag" in the details) and smart ones that fill themselves from rules (family, style, designer, foundry, classification, weight, width, OpenType feature, glyph count, italic, monospace, variable, favorite, active, date added), combined with "all" or "at least one". All the fonts of a tag can be activated at once.
- **Notes**: write a note under the name of a family in the details; the search looks into it too. It is kept in the library by family name, so it survives a new version or removing and importing the font again. A library with notes opens read-only in an earlier version of Typeshelf.
- **Languages**: English, French, German, Spanish (Spain and Latin America), Italian, Dutch, Polish, Portuguese (Brazil), Turkish, Russian, Ukrainian, Japanese, Korean and Chinese (simplified and traditional). Typeshelf follows the system language, or the one chosen in Settings › General.
- **Updates**: at most once a day, Typeshelf asks GitHub whether a newer release exists and offers “Install and restart” in a banner. Each update is signed, and the app only installs one signed with the project's update key. Nothing about your fonts or documents is sent. Turn it off, or check by hand, in Settings › General. Only the AppImage, macOS and Windows can replace themselves: a `.deb` or `.rpm` shows a link to the release instead.

## Install

Download the file for your system from the [latest release](https://github.com/manuelebeh/typeshelf/releases/latest):

| System | File |
|---|---|
| macOS 10.15 or later (Apple silicon and Intel) | `.dmg` |
| Windows 10 or later | `.msi` or `-setup.exe` |
| Linux | `.deb`, `.rpm` or `.AppImage` |

The builds are not signed yet, so each system asks to confirm the first launch:

- **macOS**: open Typeshelf once, then **System Settings › Privacy & Security › Open Anyway**. Or, after moving it to Applications: `xattr -dr com.apple.quarantine /Applications/Typeshelf.app`.
- **Windows**: in the SmartScreen dialog, **More info › Run anyway**.
- **Linux**: make the AppImage executable (`chmod +x`), or install the `.deb` or `.rpm` package.

Once installed, Typeshelf updates itself (see Updates above). A copy installed before that existed, such as v0.1.0, has to be replaced by hand once.

## Development

Requirements: Node 20+, Rust stable, and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```bash
npm install
npm run tauri dev
```

`npm run dev` alone opens the interface in a regular browser with demo data (`src/dev/mock.ts`, fonts that ship with macOS). That mode is never included in a build. Add `?stress=200000` to the address to try the interface on a very large library; the browser console shows how long each redraw takes.

## Build

```bash
npm run tauri build
```

A tag such as `v0.1.0` builds every system on GitHub Actions and leaves a draft release (`.github/workflows/release.yml`). The tag must match the version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`. The manifests of the plugins (`plugins/*/manifest.json`, `plugins/*/CSXS/manifest.xml`, the Sketch one) carry the same version, and a test fails when they differ.

The workflow signs what it can sign, according to the secrets of its `release` environment (listed at the top of the file): macOS with a Developer ID certificate, Windows through SignPath ([.signpath](.signpath/README.md)), and every installer for automatic updates. For the updates, generate a key once with `npx tauri signer generate -w typeshelf.key`, put its public half in `plugins.updater.pubkey` of `src-tauri/tauri.conf.json`, and keep the private half safe: without it, no installed copy can update again. A local `npm run tauri build` needs none of this; add `--config src-tauri/tauri.updater.conf.json` and the key in `TAURI_SIGNING_PRIVATE_KEY` to produce the update files. Once the draft release is published, `latest.json` makes the app offer it.

## Tests

```bash
cd src-tauri && cargo test
```

The end-to-end test (import, deduplication, real activation, collections, tags) runs when `TYPESHELF_TEST_FONTS` points to a folder holding at least one variable font, one `.ttc` collection and `Feather.ttf` (a font not installed on the system):

```bash
TYPESHELF_TEST_FONTS=/path/to/fonts cargo test
```

To regenerate the screenshots from the demo data, run `npm run dev` in one terminal and `npm run screenshots` in another (it needs Google Chrome).

Every interface string needs a French entry in `src/locales/fr.ts`. Check it with:

```bash
npm run i18n:check
```

## Activation per OS

| OS | Permanent | Temporary |
|---|---|---|
| macOS | CoreText, user scope | CoreText, session scope, removed on quit |
| Windows | `AddFontResourceEx` + a value in `HKCU\…\Fonts` (Windows 10 1809+) | `AddFontResourceEx` only, removed on quit |
| Linux | link in `~/.local/share/fonts/typeshelf` + `fc-cache` | link in `…/fonts/typeshelf-temporary`, deleted on quit |

CI activates and deactivates a downloaded font for real on all three systems, temporarily and permanently. To tell whether a font a plugin asks for is already available, Typeshelf asks CoreText on macOS, fontconfig on Linux and GDI on Windows (by full name, since GDI has no PostScript names), on top of the fonts it finds in the system folders.

## Data

Everything lives in the app's data folder (`~/Library/Application Support/dev.typeshelf.app` on macOS) unless you move a library elsewhere:

- `Libraries/Typeshelf.typeshelf`: the default library. A library package holds `library.tslibrary` (its identity), `Fonts/` (copied fonts) and `journal/` (one append-only file of changes per computer).
- `Caches/`: one SQLite database per library, rebuilt from its journals.
- `machine.sqlite`: what belongs to this computer, such as activations and the list of known libraries.
- `google-fonts.json`: the cached Google Fonts catalog.

The library of an earlier version is moved into the default package on first launch. The old database is kept as `library.sqlite.migrated`.

## Code signing policy

Windows releases are signed through [SignPath](https://signpath.io), with a certificate from the [SignPath Foundation](https://signpath.org), which offers it free to open-source projects. Until the Foundation accepts Typeshelf, the Windows build stays unsigned. When it does, the credit line is: *Free code signing provided by SignPath.io, certificate by SignPath Foundation.*

- **Where it is built**: only the release workflow ([release.yml](.github/workflows/release.yml)) on GitHub Actions, from a version tag. SignPath checks that the file it signs comes from that workflow in this repository.
- **Who decides**: Typeshelf has one maintainer, [manuelebeh](https://github.com/manuelebeh), who writes, reviews and approves what gets signed. Other contributors' changes reach a release only by being merged by the maintainer.
- **What it signs**: the Windows executable and its installers, nothing else.
- **Privacy**: signing sends the build to SignPath, not any data about its users. Typeshelf itself has no telemetry; its only network requests are to Google Fonts (if you use it) and to GitHub to look for updates.

macOS builds are signed ad hoc until a Developer ID certificate is configured in the workflow, and Linux builds are not signed. Every update is also signed with the project's own update key, whatever the system: this is what the app checks before it installs one.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). To report a vulnerability, see [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE).
