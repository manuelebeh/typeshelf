# 1. A library is a set of append-only journals

Status: accepted (in place since November 2026)

## Context

A library can sit in iCloud Drive, Dropbox or on a network drive and be open on several computers, with no server and no account. A sync service moves whole files: two computers writing the same database would overwrite each other.

## Decision

Each computer appends its changes to its own file in `journal/`. The library is what replaying every journal gives, in the order of hybrid logical clocks. The SQLite database in `Caches/` is only a cache, rebuilt from the journals.

## Consequences

- `Op` (`src-tauri/src/library/journal.rs`) is a file format. Journals already written must stay readable, so an existing operation is never renamed, removed or given another meaning.
- A version that meets an operation it does not know opens the library read-only. Adding one has that cost for everyone who has not updated.
- Changing the cache is free; changing a journal is not.
