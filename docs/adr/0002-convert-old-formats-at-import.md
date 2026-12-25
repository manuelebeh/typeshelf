# 2. Old font formats are converted at import

Status: accepted (in place since December 2026)

## Context

Type 1 fonts, `.dfont` files and Mac suitcases are not read by the rest of the app. The alternative was to keep the original and give every reader (preview, details, activation, plugins) a second path to a readable copy.

## Decision

An import turns them into plain `.ttf` or `.otf` files in the data folder (`converted/`), and the library keeps those. Everything after the import handles ordinary fonts only. Web fonts (WOFF, WOFF2) follow the same path when they are not blocked.

## Consequences

- The system activates the converted file, not the original.
- Type 1 hints are lost; outlines, metrics and names are kept.
- Some licences forbid conversion, so the app asks before converting Type 1 fonts.
- A new old format needs a converter, and nothing else in the app.
