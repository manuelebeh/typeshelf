# Steering journal

One line each time an agent has to be corrected on the same thing again. The second time, the correction becomes a rule, in the strongest place that fits: a check in `test.sh` or a hook first, a permission next, a line of `AGENTS.md` last.

Every few weeks, reread it and remove from `AGENTS.md` the lines that no longer prevent anything.

| Date | What had to be corrected | Times | Where the rule lives now |
|---|---|---|---|
| 2026-11 | Tool attribution added to a commit or a pull request | 2 | `attribution` in `.claude/settings.json`, `AGENTS.md` |
| 2026-12 | Private notes of `docs/` committed | 1 | `tools/hooks/block-commands.mjs` (no `git add -A`), `AGENTS.md` |
