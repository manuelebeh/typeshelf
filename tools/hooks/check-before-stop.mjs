// Stop hook of Claude Code and Codex: runs test.sh when the code changed, and sends the agent back to work when
// it fails (exit code 2). Never loops: an agent already sent back may stop, and after MAX_BLOCKS refusals in a
// row without a success the hook only warns.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const MAX_BLOCKS = 3;
const CODE = ["src", "src-tauri", "plugins", "tools", "index.html", "package.json", "package-lock.json", "tsconfig.json", "vite.config.ts", "rust-toolchain.toml", "test.sh"];

let text = "";
for await (const chunk of process.stdin) text += chunk;
const input = JSON.parse(text);

const git = (cwd, ...args) => spawnSync("git", args, { cwd, encoding: "utf8", maxBuffer: 1 << 26 });
const root = git(input.cwd ?? process.cwd(), "rev-parse", "--show-toplevel").stdout?.trim();
if (!root || !existsSync(join(root, "test.sh"))) process.exit(0);

// Nothing to check when the code is that of main: a question, a review, a change of documentation.
const base = git(root, "merge-base", "main", "HEAD").stdout.trim();
const files = git(root, "ls-files", "-co", "--exclude-standard", "--", ...CODE).stdout.split("\n").filter(Boolean).sort();
const untracked = git(root, "ls-files", "-o", "--exclude-standard", "--", ...CODE).stdout.trim();
if (base && !untracked && git(root, "diff", "--quiet", base, "--", ...CODE).status === 0) process.exit(0);

const hash = createHash("sha256");
for (const file of files) {
  const path = join(root, file);
  hash.update(`${file}\0`).update(existsSync(path) ? readFileSync(path) : "deleted");
}
const code = hash.digest("hex");

const folder = join(tmpdir(), "typeshelf-hooks");
const memory = join(folder, `${createHash("sha256").update(root).digest("hex").slice(0, 16)}.json`);
let state = {};
try {
  state = JSON.parse(readFileSync(memory, "utf8"));
} catch {
  // First time.
}
const save = (next) => {
  try {
    mkdirSync(folder, { recursive: true });
    writeFileSync(memory, JSON.stringify(next));
    return true;
  } catch {
    return false;
  }
};
if (state.passed === code) {
  if (state.blocks) save({ passed: code });
  process.exit(0);
}

const warn = (message) => {
  console.log(JSON.stringify({ systemMessage: message }));
  process.exit(0);
};
const run = spawnSync("./test.sh", { cwd: root, encoding: "utf8", maxBuffer: 1 << 26 });
if (run.status === 0) {
  save({ passed: code });
  process.exit(0);
}
if (run.status !== 1) warn(`test.sh could not run: ${(run.stderr || String(run.error ?? "")).trim().slice(-300)}`);

const failed = [...run.stdout.matchAll(/^=== (\S+) failed$/gm)].map((m) => m[1]).join(", ");
if (input.stop_hook_active) warn(`test.sh still fails (${failed}). The agent was already sent back once.`);
const blocks = (state.blocks ?? 0) + 1;
if (blocks > MAX_BLOCKS) warn(`test.sh still fails (${failed}), after ${MAX_BLOCKS} refusals in a row.`);
// A refusal that cannot be counted could repeat for ever.
if (!save({ ...state, blocks })) warn(`test.sh fails (${failed}).`);
console.error(`test.sh fails (${failed}). Fix the cause, not the check; if you cannot, say so to the user.\n${run.stdout.slice(-6000)}`);
process.exit(2);
