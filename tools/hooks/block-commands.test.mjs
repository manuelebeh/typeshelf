import assert from "node:assert/strict";
import { test } from "node:test";
import { refuse } from "./block-commands.mjs";

const refused = [
  "git push --force",
  "git push origin main --force",
  "git push -uf origin main",
  "git push --force-with-lease origin x",
  "git push origin +main",
  "git -C /tmp/x push origin main -f",
  "git -c push.default=current push --force",
  "npm test && git reset --hard HEAD~1",
  "FOO=1 /usr/bin/git reset HEAD~1 --hard",
  "bash -lc 'git reset --hard'",
  'echo "$(git clean -fd)"',
  "git clean -fdx",
  "git add -A",
  "git add src/main.ts .",
  "cd docs\ngit add --all",
  "git commit --no-verify -m x",
  "git commit -nm x",
  "git -c core.hooksPath=/dev/null commit -m x",
  "cat <<EOF > notes\nhello\nEOF\ngit push -f",
];
const allowed = [
  "git push origin main",
  "git push -u origin feat/force-field",
  "git push -o ci.skip origin main",
  "git reset HEAD src/main.ts",
  "git clean -nd",
  "git add src/main.ts docs/adr/0001-append-only-journals.md",
  "git add ./src",
  "git commit -m 'docs: explain git push --force and git add -A'",
  "git commit -mnote",
  "git commit -am 'fix: a thing'",
  "git commit -F - <<'EOF'\nfix: x\n\ngit reset --hard is refused\nEOF",
  'git commit -m "$(cat <<\'EOF\'\nfix: x\n\ngit add -A\nEOF\n)"',
  "grep -rn 'git push --force' .",
  "echo git add .",
  "rm -f notes.txt",
];

for (const command of refused) test(`refuses ${JSON.stringify(command)}`, () => assert.ok(refuse(command)));
for (const command of allowed) test(`allows ${JSON.stringify(command)}`, () => assert.equal(refuse(command), null));
