// PreToolUse hook of Claude Code and Codex: refuses git commands that lose work or skip the checks, wherever
// the option stands in the line (the prefix rules of Codex miss `git push origin main --force`).
// A guardrail against mistakes, not a security boundary: that is the sandbox.
import { pathToFileURL } from "node:url";

const SEPARATORS = new Set([";", "&", "|", "\n", "(", ")", "{", "}"]);
const WRAPPERS = new Set(["command", "builtin", "exec", "env", "sudo", "time", "nohup", "nice", "xargs", "then", "do", "else", "!"]);
const GIT_OPTIONS_WITH_VALUE = new Set(["-C", "-c", "--git-dir", "--work-tree", "--namespace", "--config-env"]);

/** Splits a script into commands, each a list of words. Quoted text stays one word. */
function commands(script) {
  // The body of a heredoc is text, not commands.
  const text = script.replace(/\\\n/g, " ").replace(/<<-?\s*(['"]?)(\w+)\1([^\n]*)\n[\s\S]*?\n\s*\2(?=\s|\)|$)/g, "$3");
  const found = [];
  let words = [];
  let word = null;
  const endWord = () => word !== null && (words.push(word), (word = null));
  const endCommand = () => (endWord(), words.length && found.push(words), (words = []));
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === "'" || c === '"') {
      word ??= "";
      for (i++; i < text.length && text[i] !== c; i++) {
        if (c === '"' && text[i] === "\\") i++;
        word += text[i] ?? "";
      }
    } else if (c === "\\") word = (word ?? "") + (text[++i] ?? "");
    else if (c === "#" && word === null) while (i + 1 < text.length && text[i + 1] !== "\n") i++;
    else if (SEPARATORS.has(c) || c === "`") endCommand();
    else if (/\s/.test(c)) endWord();
    else word = (word ?? "") + c;
  }
  endCommand();
  return found;
}

/** The letters of short options (`-am`), without the value glued to one that takes a value. */
const letters = (arg, withValue = "") => {
  if (!/^-[a-zA-Z]/.test(arg)) return "";
  const at = [...arg].findIndex((l, i) => i > 0 && withValue.includes(l));
  return arg.slice(1, at < 0 ? undefined : at + 1);
};

function refuseGit(words) {
  let i = 0;
  for (; i < words.length && words[i].startsWith("-"); i++) {
    if (/^core\.hookspath=/i.test(words[i + 1] ?? "") && words[i] === "-c") return "Do not skip the git hooks.";
    if (GIT_OPTIONS_WITH_VALUE.has(words[i])) i++;
  }
  const args = words.slice(i + 1);
  const has = (...options) => args.some((a) => options.includes(a));
  switch (words[i]) {
    case "push":
      if (has("--force", "--mirror") || args.some((a) => a.startsWith("--force-") || letters(a, "o").includes("f") || /^\+\S/.test(a)))
        return "Never force push. Push a new commit instead.";
      break;
    case "reset":
      if (has("--hard")) return "git reset --hard loses uncommitted work. Ask the user to run it.";
      break;
    case "clean":
      if (!has("--dry-run") && !args.some((a) => letters(a, "e").includes("n"))) return "git clean deletes untracked files for good. Ask the user to run it.";
      break;
    case "add":
      if (has("--all", ".", "./", ":/", "*") || args.some((a) => letters(a).includes("A")))
        return "Private notes stay untracked in docs/. Stage explicit paths.";
      break;
    case "commit":
      if (has("--no-verify") || args.some((a) => letters(a, "mFCct").includes("n"))) return "Do not skip the check of the commit message: fix the message.";
  }
  return null;
}

/** Why this script is refused, or null. */
export function refuse(script, depth = 0) {
  if (depth > 4) return null;
  for (const words of commands(script)) {
    let i = 0;
    while (i < words.length && (/^\w+=/.test(words[i]) || WRAPPERS.has(words[i]))) i++;
    const name = (words[i] ?? "").split("/").pop();
    const rest = words.slice(i + 1);
    const reason = name === "git" ? refuseGit(rest) : null;
    if (reason) return reason;
    // `sh -c "…"`, `eval "…"` and "$(…)" hold a script of their own.
    const inner = words.filter((w) => /\$\(|`/.test(w));
    if (name === "eval") inner.push(rest.join(" "));
    if (/^(ba|z|da)?sh$/.test(name)) inner.push(...rest.filter((_, at) => /^-\w*c$/.test(rest[at - 1] ?? "")));
    for (const script of inner) {
      const nested = refuse(script, depth + 1);
      if (nested) return nested;
    }
  }
  return null;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  let text = "";
  for await (const chunk of process.stdin) text += chunk;
  const command = JSON.parse(text).tool_input?.command;
  const reason = typeof command === "string" ? refuse(command) : null;
  if (reason) {
    console.error(`Refused: ${reason}`);
    process.exit(2);
  }
}
