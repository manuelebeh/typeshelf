# Translating the interface

The English text of the interface is the key of every translation. `src/locales/<code>.ts`
holds one language: `{ "English text": "translation" }`.

- **Add a text**: write `t("English text")` (or `tn(n, "one", "other")`) in the code, then add the
  French entry (`npm run i18n:check` fails without it) and, when you can, the others.
- **A language that is not complete** is fine: a missing text shows English.
- **Placeholders** (`{n}`, `{name}`…) must be the same as in the English text; the check fails otherwise.
- **Plurals** use the English pair (`one`, `other`). A language with more forms adds them under
  `"<other text>|<category>"` with the category `zero`, `two`, `few` or `many`
  (Russian: `"{n} fonts|few"`); the `other` entry is the fallback.
- **Offering a language**: set `ready: true` for it in `LOCALES` (`src/i18n.ts`) once its texts are
  translated. Only ready languages appear in Settings and are chosen from the system language.
- **Regional variants** (`es-419`) may start from another language and override what differs.

Machine-written translations should be read by a native speaker before a release.
