---
name: change
description: The loop for a change to Typeshelf's code - explore, plan, implement in small slices, verify, have it reviewed. Use for a feature, a bug fix or a refactoring that touches more than one place. Not for a question, a review or a one-line fix.
---

# Making a change

## 1. Explore

Read the code the change touches, its tests, and the traps in `AGENTS.md`. Write nothing.
For a bug, reproduce it first: a failing test, or the exact steps. No reproduction, no fix: say what is missing.

## 2. Plan

Give the user, in a few lines:

- **Done when**: two to five results someone can observe, each with how it will be checked.
- **Slices**: the smallest steps that each leave `./test.sh` green.
- **Cannot be checked here**: another system, a design application, the real library.

Wait for their agreement when the plan changes the journal format, the local API, updates, the removal of files, or a dependency. Otherwise go on.

## 3. Implement, one slice at a time

Write the test, then the code, run `./test.sh`, commit. When a check fails, find the cause before going on. Never weaken a test or a check to get past it: if one looks wrong, stop and say why.

## 4. Verify

Take each "Done when" and get its proof: a command and its output, or what you saw in `npm run dev`. The demo is not the app: it reads no font and calls no system.

## 5. Review

Run `git diff main...HEAD > review.diff` (ignored by Git), then ask the `reviewer` agent, giving it only the "Done when" list and that file. Not your reasoning: it would share your blind spots.
In Codex the reviewer has the same rights as you: check that `git status` is the same after it.

Check each finding against the code before acting on it. Fix the real ones, answer the others in one line. Two rounds at most, then leave what remains to the user.

## 6. Report

Each "Done when" with its proof, what was not checked, and the findings you did not follow. The pull request template asks for the same.

If the user had to correct you on something they had already corrected before, add a line to `docs/journal-steering.md`.
