# Typeshelf plugins

Panels that, when a document opens, list the fonts it uses and ask Typeshelf to activate the
missing ones: from the library, or downloaded from Google Fonts when the family exists there.
Typeshelf must be running.

The Photoshop, Illustrator, After Effects, InDesign, InCopy and Sketch plugins also work the other way round, from
Typeshelf:

- **Apply a font**: right-click a family or a style in Typeshelf, *Apply in Photoshop*. The font is
  activated until Typeshelf quits if need be, then set on the selected text, as one undo step.
- **Drag a font onto the canvas**: drag a card or a style out of the Typeshelf window and let go over
  the application. Typeshelf looks at which application is under the pointer (its name only, never its
  content) and, when that one has its panel open, applies the font exactly like *Apply*. The font goes
  to what is selected there, not to the layer under the pointer. Over any other application nothing
  happens; over a design application without the panel open, Typeshelf says so. macOS and Windows.
- **Preview in your design**: the toolbar button in Typeshelf, which names the connected
  application (or lists them when there are several), or *Preview in Typeshelf* in the
  panel (in Sketch, in **Plugins ▸ Typeshelf**), shows the selected text in every family with its lines,
  color, spacing, leading, alignment, case, OpenType settings, glyph scaling, outline and shadow.
  The cards frame it on its whole **artboard** (or composition), on the **area** around it, or show
  the **text only**; in the first two the size follows the artboard. Warps, other effects, text on a
  path and mixed styles are not reproduced, and the bar says so. The document only changes with
  *Apply* or a double-click.

Photoshop applies to whole text layers (the ones selected in the Layers panel), even while editing a
few characters. Illustrator applies to the highlighted range, or to the whole of each selected text
object. After Effects applies to the text layers selected in the active composition (every Source
Text keyframe of each), Sketch to the selected text layers. InDesign and InCopy apply to the highlighted
text, or to the text of each selected text frame, as one step of the history; their preview shows the
text alone (no picture of the page behind it). Figma does not offer this yet.

## Fonts of a document

Every plugin reports the fonts of the open document to Typeshelf, which shows a **card**: missing,
of another version, not activated, activated by Typeshelf, already available. It opens on its own
when something was activated or there is a new problem; reopen it by right-clicking the design
button of the toolbar, or from **Insights ▸ Documents**.

**Versions** come from Illustrator (the saved document's metadata), InDesign and After Effects
24.5+. Photoshop, Sketch and Figma only give names. With a version, Typeshelf activates the copy of
that version, and turns off another version it had turned on itself (a permanent activation stays
permanent; a collection holding other styles is left alone). A font installed on the system is never
touched: the difference is only shown. The versions are those the libraries keep: import the other
one into any of them.

The panels follow the system language, in the languages of the app, with English as the fallback.

| Folder           | Application                       | Technology                    |
| ---------------- | --------------------------------- | ----------------------------- |
| `photoshop/`     | Photoshop 2023 (24.2) and later   | UXP (manifest v5)             |
| `illustrator/`   | Illustrator 2021 (25) and later   | CEP + ExtendScript            |
| `after-effects/` | After Effects 2024 (24) and later | CEP + ExtendScript            |
| `indesign/`      | InDesign and InCopy 2019 (14) and later | CEP + ExtendScript            |
| `premiere/`      | Premiere Pro 25.6 and later       | UXP (manifest v5)             |
| `sketch/`        | Sketch (tried in 2026.1)          | Sketch plugin (JavaScript)    |
| `figma/`         | Figma desktop app                 | Figma plugin (sandbox + panel)|
| `shared/`        | Common panel (`panel-core.js`, `panel.css`), CEP plumbing (`cep.js`), the Figma panel's adapter and build script, and a preview page | - |

`panel-core.js` and `panel.css` (and `cep.js` for the CEP plugins) are copied into each folder, because
every plugin must be self-contained: after changing `shared/`, run `npm run plugins:sync`. It also
rebuilds `figma/ui.html`, which inlines the panel (Figma loads one HTML file).
`npm run dev`, then open `/plugins/shared/preview.html` to see the panel with sample data.

## Installing from Typeshelf

**Settings ▸ Plugins** lists the plugins bundled with the app, with an *Install*, *Install update* or
*Remove* button for each one (macOS and Windows; Sketch is macOS only):

| Plugin | Copied to (`~/Library/Application Support/` on macOS, `%APPDATA%\` on Windows) |
| --- | --- |
| Photoshop | `Adobe/UXP/Plugins/External/dev.typeshelf.photoshop`, registered in `Adobe/UXP/PluginsInfo/v1/PS.json` |
| Illustrator | `Adobe/CEP/extensions/dev.typeshelf.illustrator` |
| After Effects | `Adobe/CEP/extensions/dev.typeshelf.aftereffects` |
| InDesign, InCopy | `Adobe/CEP/extensions/dev.typeshelf.indesign` (one panel for both) |
| Sketch | `com.bohemiancoding.sketch3/Plugins/Typeshelf.sketchplugin` |
| Figma | `figma-plugin` in Typeshelf's data folder (macOS: `~/Library/Application Support/dev.typeshelf.app`) |

- Photoshop must be closed while its plugin is installed or removed, because it rewrites `PS.json`
  when it quits. Other entries of `PS.json` are kept as they are.
- Figma has no folder to drop a plugin into. Installing copies it, then you import it once: **Plugins ▸
  Development ▸ Import plugin from manifest…** and choose `manifest.json` in that folder (Typeshelf
  shows it). The copy carries a secret token (`figma-token` in the data folder, written into
  `ui.html`); removing the plugin deletes the token, installing again makes a new one.
- Illustrator, After Effects and InDesign only load unsigned CEP extensions in debug mode. When the bundled
  extension has no signature (`META-INF/signatures.xml`), installing it sets `PlayerDebugMode` to `1`
  for CSXS 9 to 13 where it was off, and removing the last Typeshelf extension removes the keys
  Typeshelf set (recorded in `plugins.json` in the app's data folder).
- An application that is open loads a newly installed plugin after a restart.
- Hidden files such as `.debug` are not copied.

## Installing for development

### Premiere Pro

Not installed by the one-click installer yet: Premiere has no folder Typeshelf is known to be able to
register a plugin in.

1. Install **UXP Developer Tool** from the Creative Cloud app.
2. *Add Plugin*, choose `plugins/premiere/manifest.json`, then *Load*.
3. The panel is in **Window ▸ UXP Plugins ▸ Typeshelf**.

Limits of what Premiere gives a plugin: the font of a text graphic can only be read from the text
value of a clip's parameter (`MogrtText.getFontName()`, documented since Premiere 27.0), so on 25.6 to
26.x the panel finds no fonts. It cannot apply a font to a graphic, and Premiere has no event for a
changed project: the panel looks at the active sequence every three seconds.

### Photoshop

1. Install **UXP Developer Tool** from the Creative Cloud app.
2. *Add Plugin*, choose `plugins/photoshop/manifest.json`, then *Load*.
3. The panel is in **Plugins ▸ Typeshelf**.

To distribute it, *Package* in UXP Developer Tool produces a `.ccx` that installs with a double-click.

### Illustrator, After Effects, InDesign and InCopy

Unsigned CEP extensions only load in debug mode:

```bash
defaults write com.adobe.CSXS.12 PlayerDebugMode 1
```

```bash
ln -s "$PWD/plugins/illustrator" ~/Library/Application\ Support/Adobe/CEP/extensions/typeshelf
```

```bash
ln -s "$PWD/plugins/after-effects" ~/Library/Application\ Support/Adobe/CEP/extensions/typeshelf-aftereffects
```

```bash
ln -s "$PWD/plugins/indesign" ~/Library/Application\ Support/Adobe/CEP/extensions/typeshelf-indesign
```

Restart the application: **Window ▸ Extensions ▸ Typeshelf**. The extension also loads in the
background at startup, to check documents even when the panel is closed.
To distribute it without debug mode, it must be signed with `ZXPSignCmd`.

In debug mode, the `.debug` file opens the panel's developer tools at
`http://localhost:8088` (Illustrator), `http://localhost:8089` (After Effects) or `http://localhost:8090` (InDesign). It is only
meant for development.

### Sketch

```bash
ln -s "$PWD/plugins/sketch/Typeshelf.sketchplugin" ~/Library/Application\ Support/com.bohemiancoding.sketch3/Plugins/
```

(or double-click `Typeshelf.sketchplugin`, which copies it). Without a webview library, Sketch has
no permanent panel: the plugin acts on its own when a document opens and answers with a message at
the bottom of the window. **Plugins ▸ Typeshelf** offers *Activate Missing Fonts*, *Preview in
Typeshelf* and *Settings…* (automatic activation, Google Fonts, duration). From Sketch's launch on,
or from the first document opened after installing, the plugin asks Typeshelf every second whether
there is something to do.

### Figma

Installing from Typeshelf is the simplest way, because it writes the token the panel needs. By hand,
run `npm run plugins:sync`, replace `__TYPESHELF_TOKEN__` in a copy of `figma/ui.html` with the
content of `figma-token` in Typeshelf's data folder, and import that copy's `manifest.json` in Figma
(**Plugins ▸ Development ▸ Import plugin from manifest…**). The panel is in **Plugins ▸ Development ▸ Typeshelf**.

## Local API

Typeshelf listens on `http://localhost:47391` (it can be turned off in Settings ▸ Plugins).

```http
GET  /v1/status
POST /v1/fonts/status      { "fonts": [...] }  → available? in the library? (read-only)
POST /v1/fonts/activate
X-Typeshelf-Client: Photoshop
Content-Type: application/json

{ "fonts": ["Lora-Bold", { "name": "ClientBrand-Black", "version": "Version 2.001" }],
  "document": "poster.psd", "scope": "temporary", "google": true }
```

A font is its PostScript name, or `{ name, version?, installed?, appLists? }` (`installed` is what
the application says, absent when it cannot tell). With `document`, `/v1/fonts/status` takes the
list as all the fonts of that document and shows it in Typeshelf. Each status answers `name`,
`available`, `inLibrary`, `version?`, `otherVersion` (the copy in use is of another version) and
`canMatch` (activating would fix it).

Answer: `{ "results": [{ "name", "status", "family?", "source?", "message?" }] }` where `status` is one
of `system` (installed on the system), `active` (already active), `activated` (activated by this
request, `source` = `library` or `google`), `missing`, `error`. `scope` is `temporary` (until
Typeshelf quits, the default) or `persistent`. A result may also carry `version`, `wantedVersion`,
`versionMismatch` (the copy in use is not of the version asked) and `replaced` (the version turned
off to use the right one).

A request sent on its own when a document opens carries `"auto": true`. If the user chose *Ask before
activating* in Settings › Plugins, Typeshelf then activates nothing: it answers `{ "results": [],
"asked": true }` and shows the document card, where the user activates from. Requests without `auto`
(the panel's own button) always activate.

A plugin cannot be called, so the plugins that can apply a font poll every second:

```http
POST /v1/bridge/poll       { "document?": "poster.psd", "can": ["apply", "selection"] }
POST /v1/bridge/result     { "id", "kind", "ok", "error?", "count?", "selection?" }
POST /v1/bridge/selection  { "selection": { "text", "font?", "size?", "color?", "tracking?", "count", … } }
```

The first answers `{ "commands": [{ "id", "kind": "apply" | "selection", "font?" }] }`; `font` is a
PostScript name. The second reports on one command, with `error` set to `no_document`,
`no_selection`, `font_unavailable`, `font_refused` or a message. The third is the panel's button. A plugin silent for
5 seconds counts as closed, and a command it did not pick up within 10 seconds is dropped. All three
require `X-Typeshelf-Client`.

Besides the fields above, a `selection` may carry the following. Everything is optional, and an
invalid value is ignored. Lengths are in the unit of `size` (pixels or points, as long as all agree);
colours are `#rrggbb`.

| Field | Value |
| ----- | ----- |
| `leading` | between baselines; absent when automatic |
| `align` | `left`, `center`, `right`, `justify` |
| `case` | `upper`, `smallCaps`, `allSmallCaps` |
| `features` | OpenType tags: `["onum", "liga 0"]` |
| `scaleX`, `scaleY` | glyph scaling, `1` unscaled |
| `stroke` | `{ color, width }`, `width` being what shows beyond the letters |
| `shadow` | `{ color, x, y, blur }`, `y` downwards |
| `approximate` | what cannot be reproduced: `warp`, `effects`, `path`, `mixed` |
| `frame` | `{ x, y, width, height, rotation, wrap }`: box of the text before rotation (degrees, clockwise), from the top left of its artboard; `wrap` when the text wraps in `width` |
| `artboard` | `{ width, height }`; `frame` and `artboard` go together |
| `backdrop` | `{ image }`: PNG or JPEG in base64 of the artboard without the selected text, 1600 px at most on its long side |

`/v1/bridge/result` and `/v1/bridge/selection` take bodies up to 16 MB, the other routes 64 KB. The
picture stays in memory, only the last one, and is never written to disk by Typeshelf.

Figma's panel uses the same three font calls under `/v1/figma/…` (`status`, `fonts/status`,
`fonts/activate`): its iframe has no origin (`Origin: null`), so these routes answer the CORS preflight
for that origin only, and every other request must carry `X-Typeshelf-Token`, the token written into
the installed plugin. Wrong or missing token: `401`.

Safeguards: it listens on the loopback interface only (`127.0.0.1` and `[::1]`); the `Host` header
must be `127.0.0.1:47391`, `localhost:47391` or `[::1]:47391` (against DNS rebinding); any request
carrying a web `Origin` is refused; activation requires the `X-Typeshelf-Client` header, which a
browser only sends after a CORS preflight that Typeshelf always refuses.

## Known limits

- Document versions and the card: covered by tests and the app's demo mode. **Not tried** inside
  Illustrator, InDesign, After Effects or Sketch.
- Design preview: tried from the installed panel to the cards in Photoshop 2026, Illustrator 2026,
  After Effects 2026 and Sketch 2026.1. **Not tried**: Windows. Only one selected text is placed and
  styled: the first that is not hidden. The web view does not set text exactly as the application
  does: lines are centred on the box of the original, and a wider font runs past it.
  - Photoshop hides the text in a history state it then discards, after showing it again: otherwise a
    later Undo brings it back hidden. No picture while Photoshop is busy (typing in a text layer, a
    dialog open).
  - Illustrator makes the text transparent for the time of the export, then undoes that step: an
    Undo entry that changes nothing remains.
  - After Effects hides the layers for the time of the `saveFrameToPng` call, in one undo step that
    changes nothing. After Effects 2026 writes the picture even with *Allow Scripts to Write Files
    and Access Network* off; a version that refuses sends the text without a picture. Parented and
    3D layers are not framed.
  - Sketch hides the layers while exporting, which marks the document as edited. Rotations of the
    groups holding the text are ignored. A text lying directly on the page is not framed.
- Illustrator (tried in Illustrator 2026): its scripting API throws an error (`GFKU`) when reading
  the font of a text whose font is missing, and adds a fake record carrying its name to
  `app.textFonts`. The panel therefore reads the font list from the file's XMP metadata
  (`xmpTPg:Fonts`), completed with the font of each readable text frame, and asks Typeshelf
  (`/v1/fonts/status`, CoreText on macOS) which ones are really available. The metadata dates from
  the last save, which is the right moment, since fonts are missing when a file opens.
  A font applied to text it has no letters for only lands on the spaces: the panel checks the first
  letter and undoes the change.
- Photoshop (tried in Photoshop 2026): the manifest's network permission only works with a host
  name without a port (`http://localhost`), not with `127.0.0.1`; Typeshelf therefore also listens
  on `[::1]`. `loadEvent: "startup"` loads the plugin when Photoshop launches, with the panel
  closed. Photoshop keeps a deactivated font in `app.fonts`: the panel lets Typeshelf decide.
  Reading names through `app.fonts` takes several seconds with a thousand fonts and freezes the
  panel; the `fontList` property of the application gives them at once. A font without the letters
  of the text (an Arabic font on Latin text) is ignored without an error: the panel reads the font
  back and leaves the layers as they were.
- Photoshop without UXP Developer Tool: the plugin can be registered in
  `~/Library/Application Support/Adobe/UXP/PluginsInfo/v1/PS.json` (with Photoshop closed), with a
  link to this folder in `…/UXP/Plugins/External/`. Photoshop only reloads it on restart.
- A font missing from the library is only found on Google Fonts if the start of its PostScript
  name matches the family name (`PlayfairDisplay-Bold` finds "Playfair Display").
- After Effects (tried in After Effects 2026): it sends CEP no event when a project opens; the
  panel therefore watches the project file every 2 s. `project.usedFonts` (24.5 and later) gives
  the fonts and `isSubstitute` the missing ones; before 24.5, the panel reads the font of each
  text layer and Typeshelf decides. Once the font is activated, After Effects puts the real one back
  in place of its substitute by itself (within a few seconds) and marks the project as modified.
  Scripts cannot read the highlighted characters, so applying works on whole layers. Before
  changing anything the panel asks each font whether it has the letters of the text
  (`FontObject.hasGlyphsFor`, After Effects 25.1 and later); older versions read the font back and
  undo. Under an expression, `value` is what the expression returns, even before expressions
  (`valueAtTime(t, true)`): the panel turns the expression off while it writes, so the layer keeps
  its own text.
- Sketch (tried in Sketch 2026.1): a missing font that is not embedded in the file is replaced in
  memory by a system font, and only the document data keeps its name (`fontNames`, outside the
  documented API; failing that, the plugin reads the fonts of the text). Fonts embedded in the file
  are loaded by Sketch and are not missing. Sketch does not redraw a text with a font activated
  after opening: the plugin therefore reopens the document, only if it has no unsaved changes
  (Sketch saves when closing), at most once a minute. Otherwise it asks to reopen it. Never call
  `replaceMissingFontsIfNecessary`: it permanently replaces the missing font.
  The loop that asks Typeshelf for commands keeps running while Sketch is in the background; an
  updated plugin only takes over after a restart of Sketch. Applying changes the font run by run
  (`setFontPostscriptName:` would give every run the size of the first), after checking that the
  font has the letters of the text. Sketch records the undo step by itself.
  Sketch rewrites the script before running it: `x[call()]` does not parse and `.id` becomes
  `.var` (write `["id"]`). `node --check` sees neither; run the plugin in Sketch.
- InDesign: written from the scripting reference and not tried in InDesign (it was not installed
  where the plugin was written). `Document.fonts` lists every font of the document with a
  `FontStatus` (installed, not available, substituted), which gives the missing ones directly. The panel
  watches the active document every 2 s instead of relying on CEP events.
- Figma: written from Figma's documentation and not tried in Figma. The plugin reads the fonts of the
  current page (`getStyledTextSegments`, up to 5000 text nodes) and compares them with
  `figma.listAvailableFontsAsync()`. Figma gives a family and a style, not a PostScript name, so the
  panel sends `Family-Style` without spaces (`Playfair Display` + `Bold Italic` →
  `PlayfairDisplay-BoldItalic`), which matches most fonts. Figma reads the font list when it starts:
  after Typeshelf activates a font, restart Figma (or reload fonts) before it can use it. Network access
  to `localhost` is only granted to plugins imported from a manifest (`devAllowedDomains`), not to
  published ones, which is why the plugin is not on the Figma Community.
