// Fails when a Tauri command is not in all three places: generate_handler! (src-tauri/src/lib.rs), the
// calls of src/api.ts and the demo data of src/dev/mock.ts. TypeScript cannot see any of these gaps.
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const names = (text, pattern) => new Set([...text.matchAll(pattern)].map((m) => m[1]));

const handler = read("src-tauri/src/lib.rs").match(/generate_handler!\[([\s\S]*?)\]/)?.[1] ?? "";
const mock = read("src/dev/mock.ts");
// The demo commands are the keys, indented by two spaces, of these two objects.
const objects = [...mock.matchAll(/^(?:const commands\b.*= \{|Object\.assign\(commands, \{)\n([\s\S]*?)^\}/gm)].map((m) => m[1]).join("\n");
const places = {
  "src-tauri/src/lib.rs (generate_handler!)": names(handler.replace(/\/\/.*/g, ""), /(\w+)\s*(?:,|$)/g),
  "src/api.ts": names(read("src/api.ts"), /\binvoke(?:<.*?>)?\(\s*"(\w+)"/g),
  "src/dev/mock.ts": names(objects, /^  (\w+)(?:,|:|\()/gm),
};

let failed = false;
const fail = (message) => {
  console.error(message);
  failed = true;
};
const all = new Set(Object.values(places).flatMap((found) => [...found]));
for (const [place, found] of Object.entries(places)) {
  // Finding nothing means the file changed shape, not that all is well.
  if (!found.size) fail(`${place}: no command found, update tools/check-commands.mjs`);
  else for (const name of all) if (!found.has(name)) fail(`${place}: ${name} is missing`);
}
if (failed) process.exit(1);
console.log(`commands: ${all.size}, the same in all three places`);
