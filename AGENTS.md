# Working on Typeshelf

What the code does not tell you. For contributors in general, see [CONTRIBUTING.md](CONTRIBUTING.md).

## Commands

Run `cargo` from `src-tauri/`, and `npm ci` once in a fresh checkout.

- What CI checks on this system, except activating a real font: `./test.sh` from the root. Prints only failures, takes a few seconds once built.
- One test: `cargo test --lib plugin_api::tests::refuses_web_pages_and_foreign_hosts`
- Commit messages, not in `test.sh` but checked by CI: `npx commitlint --from main --to HEAD`. To check each one as you commit, once per clone: `git config core.hooksPath tools/git-hooks`.

## Do not run without asking

- `npm run tauri dev`: it has the identifier of the installed app, so it opens the user's real library and turns off their temporary fonts.
- `cargo test -- --ignored`: most of these tests change the fonts of the session or download files.

To look at the interface, use `npm run dev` (port 1420, demo data).

## Traps

- A Tauri command lives in three places: `generate_handler!` in `src-tauri/src/lib.rs`, `src/api.ts` and `src/dev/mock.ts`. `test.sh` compares the three.
- `panel-core.js`, `panel.css` and `cep.js` in each plugin, and `plugins/figma/ui.html`, are copies. Edit `plugins/shared/`, then run `npm run plugins:sync`.
- `Op` in `library/journal.rs` is a file format shared between computers. Never rename or change an existing one, and a new one makes the library read-only in earlier versions. See [ADR 1](docs/adr/0001-append-only-journals.md).
- Windows and Linux code (`#[cfg]`) does not compile on a Mac: only CI checks it. Say so when you change it.
- `import_and_activate_round_trip` passes without testing anything unless `TYPESHELF_TEST_FONTS` is set. Other tests stop early when Arial or DejaVu is missing.
- A release changes the version in `package.json`, `tauri.conf.json`, `Cargo.toml` and every plugin manifest.

## Decisions

- Old formats are converted when imported, never read in place. See [ADR 2](docs/adr/0002-convert-old-formats-at-import.md).
- Default collection and tag names are translated when the library is created, not when shown: translating at display would mix them with names the user chose.
- No QuarkXPress or Affinity plugin: neither documents a way to follow open documents.
- The InDesign, InCopy and Premiere Pro plugins were written from the documentation and never run in those applications. Do not call a change there tested.

## Environment variables

None is required. `TYPESHELF_TEST_FONTS` (end-to-end test, see the README) and `TYPESHELF_WEBFONTS` (ignored WOFF test) each name a folder of fonts.

## Working on a change

Follow the `change` skill (`.agents/skills/change/SKILL.md`) for anything larger than a one-line fix. It ends with a review by the `reviewer` agent.

## Done means

- The commands above pass, and you show their output.
- What you could not check (another system, a design application) is listed.
- Changes to `plugin_api.rs`, `updates.rs` or file removal respect the safety rules of CONTRIBUTING.md.
- Files are staged by explicit path: `docs/` may hold private untracked notes.
- Commit and pull request texts carry no tool attribution or co-author line.
