// PostToolUse hook of Claude Code and Codex: formats the Rust code after an edit. Says nothing about code
// that does not parse yet: test.sh does, at the end of the turn.
import { spawnSync } from "node:child_process";
import { dirname, join, resolve } from "node:path";

let text = "";
for await (const chunk of process.stdin) text += chunk;
const { cwd = process.cwd(), tool_input: input = {} } = JSON.parse(text);
// Claude Code gives the file, Codex the patch.
const files = input.file_path ? [input.file_path] : [...String(input.command ?? "").matchAll(/^\*\*\* (?:Add|Update) File: (.+)$/gm)].map((m) => m[1].trim());
const rust = files.find((file) => file.endsWith(".rs"));
if (rust) {
  const folder = dirname(resolve(cwd, rust));
  const root = spawnSync("git", ["rev-parse", "--show-toplevel"], { cwd: folder, encoding: "utf8" }).stdout?.trim();
  if (root) spawnSync("cargo", ["fmt"], { cwd: join(root, "src-tauri") });
}
