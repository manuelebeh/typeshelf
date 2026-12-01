// Builds the `latest.json` the updater reads, from the `.sig` files of a release.
//
//   node tools/updater-manifest.mjs --tag v0.2.0 --repo manuelebeh/typeshelf --dir sigs --out latest.json
//
// `--require darwin-aarch64,windows-x86_64,linux-x86_64` makes it fail when a platform is missing, so a release that
// lacks one of its builds never gets a manifest.
//
// `--dir` holds the `.sig` files downloaded from the release. Each one sits next to the installer it signs, with the
// same name plus `.sig`; the installer itself is not needed here, only its name and its signature.

import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";

/** Which updater platforms an installer serves, by the end of its name. The first match wins. */
export const PLATFORMS = [
  { suffix: "_universal.app.tar.gz", platforms: ["darwin-aarch64", "darwin-x86_64"] },
  // The NSIS installer is the default on Windows, so a per-user install updates without asking for administrator rights.
  { suffix: "_x64-setup.exe", platforms: ["windows-x86_64", "windows-x86_64-nsis"] },
  { suffix: "_x64_en-US.msi", platforms: ["windows-x86_64-msi"] },
  { suffix: ".AppImage.tar.gz", platforms: ["linux-x86_64"] },
  { suffix: ".AppImage", platforms: ["linux-x86_64"] },
];

/** Builds the manifest. `signatures` maps an installer name to the content of its `.sig` file. */
export function manifest({ tag, repo, signatures, notes = "", date = new Date() }) {
  if (!/^v\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(tag)) throw new Error(`"${tag}" is not a version tag such as v1.2.3`);
  const platforms = {};
  for (const [name, signature] of Object.entries(signatures).sort(([a], [b]) => a.localeCompare(b))) {
    const match = PLATFORMS.find((p) => name.endsWith(p.suffix));
    if (!match) continue;
    for (const platform of match.platforms) {
      // A platform keeps the first installer that serves it.
      platforms[platform] ??= { signature: signature.trim(), url: `https://github.com/${repo}/releases/download/${tag}/${encodeURIComponent(name)}` };
    }
  }
  if (Object.keys(platforms).length === 0) throw new Error("No installer signature found");
  return { version: tag.slice(1), notes, pub_date: date.toISOString(), platforms };
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const { values } = parseArgs({
    options: { tag: { type: "string" }, repo: { type: "string" }, dir: { type: "string" }, out: { type: "string" }, notes: { type: "string", default: "" }, require: { type: "string", default: "" } },
  });
  for (const key of ["tag", "repo", "dir", "out"]) if (!values[key]) throw new Error(`Missing --${key}`);
  const signatures = Object.fromEntries(
    readdirSync(values.dir)
      .filter((file) => file.endsWith(".sig"))
      .map((file) => [file.slice(0, -".sig".length), readFileSync(join(values.dir, file), "utf8")]),
  );
  const result = manifest({ tag: values.tag, repo: values.repo, signatures, notes: values.notes });
  const missing = values.require.split(",").filter((platform) => platform && !(platform in result.platforms));
  if (missing.length) throw new Error(`No installer for ${missing.join(", ")}`);
  writeFileSync(values.out, `${JSON.stringify(result, null, 2)}\n`);
  console.log(`${values.out}: ${Object.keys(result.platforms).join(", ")}`);
}
