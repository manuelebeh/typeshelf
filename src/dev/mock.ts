/**
 * Browser-only stand-in for the Tauri backend, used by `npm run dev` when the page
 * is opened in a regular browser. It never ships: main.ts loads it only in dev mode
 * outside Tauri. Previews use fonts bundled with macOS.
 */
import type { DocumentReport, Traits, BridgeResult, Collection, DuplicateCopy, DuplicateGroup, Insights, Face, FaceDetails, GoogleFamily, Library, LibraryInfo, PluginInstallState, Scope, SmartSet, Tag, DesignSelection } from "../api";

const SUP = "/System/Library/Fonts/Supplemental";
let n = 0;

/** What the files would measure to, guessed from the class and the family, for the filters. */
const PROFILES: Record<string, Partial<Traits>> = {
  Georgia: { subclass: "transitional", xHeight: 0.7, contrast: 2.6, figures: ["oldstyle", "tabular"] },
  Didot: { subclass: "didone", xHeight: 0.62, contrast: 6.2, figures: ["lining"] },
  Verdana: { subclass: "humanist", xHeight: 0.76, contrast: 1.1, scripts: ["latin", "greek", "cyrillic"] },
  Arial: { subclass: "neo-grotesque", xHeight: 0.71, contrast: 1.2, scripts: ["latin", "greek", "cyrillic", "arabic", "hebrew"] },
  Skia: { subclass: "humanist", xHeight: 0.68, contrast: 1.4, slant: "upright" },
  Zapfino: { subclass: "calligraphic", xHeight: 0.4, contrast: 3.2 },
};
const BY_CLASS: Record<string, Partial<Traits>> = {
  serif: { subclass: "transitional", xHeight: 0.68, contrast: 3.5 },
  sans: { subclass: "geometric", xHeight: 0.73, contrast: 1.2 },
  script: { subclass: "formal", xHeight: 0.5, contrast: 2 },
  mono: { subclass: null, xHeight: 0.7, contrast: 1.1 },
};
const withTraits = (f: Face): Face => ({
  ...f,
  traits: {
    category: f.classification,
    subclass: null,
    xHeight: 0.7,
    contrast: 2,
    figures: ["lining"],
    slant: f.italic ? "italic" : "upright",
    technology: f.path.endsWith(".otf") ? "cff" : "truetype",
    color: false,
    format: f.path.split(".").pop()?.toLowerCase() ?? "ttf",
    scripts: ["latin"],
    ...BY_CLASS[f.classification],
    ...PROFILES[f.family],
    ...(f.traits ?? {}),
  },
});

const face = (path: string, family: string, style: string, extra: Partial<Face> = {}): Face => withTraits({
  id: `demo-${++n}`,
  path,
  faceIndex: 0,
  psName: `${family}-${style}`.replace(/\s/g, ""),
  family,
  style,
  fullName: `${family} ${style}`,
  weight: 400,
  width: 5,
  italic: false,
  mono: false,
  classification: "serif",
  version: "Version 1.0",
  designer: null,
  manufacturer: null,
  glyphCount: 600,
  variable: false,
  features: ["kern", "liga"],
  starred: false,
  addedAt: Date.now() / 1000 - 3600,
  available: true,
  importedOn: null,
  ...extra,
});

/** A document a plugin reported, for the card of its fonts. */
const report: DocumentReport = {
  client: "Photoshop",
  document: "Poster.psd",
  updatedAt: Date.now() / 1000,
  fonts: [
    { name: "Georgia-Regular", state: "inactive", family: "Georgia", version: "Version 5.0", wantedVersion: "5.0", replaced: null, source: null, inLibrary: true, message: null },
    { name: "Arial-BoldMT", state: "otherVersion", family: "Arial", version: "Version 5.0", wantedVersion: "7.0", replaced: null, source: null, inLibrary: true, message: null },
    { name: "Roboto-Medium", state: "missing", family: null, version: null, wantedVersion: null, replaced: null, source: null, inLibrary: false, message: null },
    { name: "Brand-Display", state: "missing", family: null, version: null, wantedVersion: null, replaced: null, source: null, inLibrary: false, message: null },
    { name: "Verdana", state: "available", family: "Verdana", version: "Version 5.0", wantedVersion: null, replaced: null, source: null, inLibrary: true, message: null },
  ],
};

const faces: Face[] = [
  face(`${SUP}/Georgia.ttf`, "Georgia", "Regular", {
    designer: "Matthew Carter",
    features: ["kern", "liga", "lnum", "onum", "pnum", "tnum"],
    versions: [{ path: "/Users/demo/Typeshelf/Fonts/Georgia/Georgia 2.ttf", faceIndex: 0, version: "Version 5.0", available: true, importedOn: null }],
  }),
  face(`${SUP}/Georgia Italic.ttf`, "Georgia", "Italic", { italic: true }),
  face(`${SUP}/Georgia Bold.ttf`, "Georgia", "Bold", { weight: 700, features: ["kern", "liga", "onum"] }),
  face(`${SUP}/Courier New.ttf`, "Courier New", "Regular", { mono: true, classification: "mono" }),
  face(`${SUP}/Skia.ttf`, "Skia", "Regular", { variable: true, classification: "sans", starred: true, features: ["kern", "liga", "smcp", "ss01", "tnum"] }),
  face(`${SUP}/Webdings.ttf`, "Webdings", "Regular", { classification: "symbol" }),
  face(`${SUP}/Didot.ttc`, "Didot", "Regular", { classification: "serif" }),
  face(`${SUP}/Trebuchet MS.ttf`, "Trebuchet MS", "Regular", { classification: "sans" }),
  face("/Volumes/Studio/Brand Grotesk.otf", "Brand Grotesk", "Regular", { classification: "sans", available: false, importedOn: "Studio iMac" }),
  face(`${SUP}/Zapfino.ttf`, "Zapfino", "Regular", { classification: "script", addedAt: 0, width: 7, features: ["calt", "kern", "liga", "salt", "swsh"] }),
];

const ADOBE = "/Users/demo/Library/Application Support/Adobe/CoreSync/plugins/livetype";
const systemFaces: Face[] = [
  face(`${SUP}/Arial.ttf`, "Arial", "Regular", { classification: "sans" }),
  face(`${SUP}/Arial Bold.ttf`, "Arial", "Bold", { classification: "sans", weight: 700 }),
  face(`${SUP}/Arial Italic.ttf`, "Arial", "Italic", { classification: "sans", italic: true }),
  face(`${SUP}/Verdana.ttf`, "Verdana", "Regular", { classification: "sans" }),
  face(`${SUP}/Times New Roman.ttf`, "Times New Roman", "Regular"),
  face(`${SUP}/Impact.ttf`, "Impact", "Regular", { classification: "display", weight: 900, width: 3, features: ["kern"] }),
  face(`${SUP}/Andale Mono.ttf`, "Andale Mono", "Regular", { classification: "mono", mono: true }),
  face(`${SUP}/Apple Chancery.ttf`, "Apple Chancery", "Chancery", { classification: "script" }),
  // Synchronised by Creative Cloud: read from its cache folder, whose files the demo stands in for.
  face(`${ADOBE}/.r/.101`, "Chalkduster", "Regular", { classification: "display" }),
  face(`${ADOBE}/.r/.102`, "Zapfino", "Regular", { classification: "script" }),
].map((f, i) => ({ ...f, id: `sys-demo-${i}`, addedAt: 1_700_000_000 + i * 86400 }));
// The demo previews the real files these cache paths stand in for.
const adobeFiles: Record<string, string> = { [`${ADOBE}/.r/.101`]: `${SUP}/Chalkduster.ttf`, [`${ADOBE}/.r/.102`]: `${SUP}/Zapfino.ttf` };

const collections: Collection[] = ["Projects", "Brand identity", "Web & screens", "To try"].map((name, i) => ({
  id: `default-col-${i}`,
  name,
  createdAt: i,
  parent: null,
}));
const membership: Record<string, string[]> = { "default-col-0": [faces[0].id, faces[1].id, faces[2].id] };
const rule = (field: string, op: string, value = "") => JSON.stringify({ match: "all", conditions: [{ field, op, value }] });
const tags: Tag[] = [
  { id: "default-tag-0", name: "Headings", color: "red", rule: null, createdAt: 0, parent: null },
  { id: "default-tag-1", name: "Body text", color: "blue", rule: null, createdAt: 1, parent: null },
  { id: "default-tag-2", name: "Handwritten", color: "purple", rule: null, createdAt: 2, parent: null },
  { id: "default-tag-3", name: "Fancy", color: "orange", rule: null, createdAt: 3, parent: null },
  { id: "default-tag-4", name: "Variable", color: "teal", rule: rule("variable", "isTrue"), createdAt: 4, parent: null },
  { id: "default-tag-5", name: "Monospace", color: "gray", rule: rule("mono", "isTrue"), createdAt: 5, parent: null },
  { id: "default-tag-6", name: "Script & calligraphy", color: "pink", rule: rule("classification", "is", "script"), createdAt: 6, parent: null },
];
const tagMembership: Record<string, string[]> = { "default-tag-0": [faces[6].id] };
const activation: Record<string, Scope> = { [faces[3].path]: "persistent", [faces[4].path]: "temporary" };

const smartSets: SmartSet[] = [];
const notes: Record<string, string> = {};

const familyFaces = (families: string[]) => faces.filter((f) => families.includes(f.family));

// `?stress=200000` adds that many synthetic faces, to try the interface on a huge library.
// Their files do not exist: the previews borrow the demo fonts.
const stressPreviews = new Map<string, string>();
{
  const wanted = Number(new URLSearchParams(location.search).get("stress")) || 0;
  const previews = [...faces, ...systemFaces].filter((f) => f.available).map((f) => f.path);
  const styles = [
    ["Regular", 400, false],
    ["Italic", 400, true],
    ["Bold", 700, false],
    ["Light", 300, false],
  ] as const;
  const classes = ["serif", "sans", "mono", "script", "display"];
  const words = ["Atlas", "Borea", "Cinder", "Delta", "Ember", "Fjord", "Gale", "Harbor", "Iris", "Juniper"];
  for (let i = 0; i < wanted; i++) {
    const family = Math.floor(i / styles.length);
    const [style, weight, italic] = styles[i % styles.length];
    const name = `${words[family % words.length]} ${words[Math.floor(family / 10) % words.length]} ${family}`;
    const added = face(`/stress/${family}/${style}.${family % 3 ? "ttf" : "otf"}`, name, style, {
      id: `stress-${i}`,
      weight,
      italic,
      width: 1 + (family % 9),
      mono: classes[family % classes.length] === "mono",
      classification: classes[family % classes.length],
      variable: family % 17 === 0,
      designer: `Designer ${family % 500}`,
      manufacturer: `Foundry ${family % 90}`,
      features: family % 4 ? ["kern", "liga"] : ["kern", "liga", "onum", "smcp", "tnum"],
      addedAt: Date.now() / 1000 - (family % 90) * 86400,
    });
    faces.push(added);
    stressPreviews.set(added.id, previews[family % previews.length]);
    if (family % 50 === 0) membership["default-col-0"].push(added.id);
    if (family % 70 === 0) tagMembership["default-tag-0"].push(added.id);
    if (family % 40 === 0) activation[added.path] = "persistent";
  }
}

/** The file behind a face id, indexed again when the demo data grew. */
let previewPaths = new Map<string, string>();
function previewPath(id: string): string {
  if (!previewPaths.has(id)) previewPaths = new Map([...faces, ...systemFaces].map((f) => [f.id, f.path]));
  const path = stressPreviews.get(id) ?? previewPaths.get(id) ?? "";
  return adobeFiles[path] ?? path;
}

function details(id: string): FaceDetails {
  const f = [...faces, ...systemFaces].find((x) => x.id === id)!;
  const chars: number[] = [];
  for (let c = 0x21; c < 0x7f; c++) chars.push(c);
  for (let c = 0xc0; c < 0x180; c++) chars.push(c);
  return {
    characters: chars,
    charactersTruncated: false,
    features: ["kern", "liga", "onum", "smcp", "ss01", "tnum"],
    // Proportions that differ a little from one font to the next, so that a comparison shows something.
    metrics: (() => {
      const seed = [...f.id].reduce((n, c) => (n * 31 + c.charCodeAt(0)) % 997, 7);
      return { unitsPerEm: 1000, ascender: 880 + (seed % 60), descender: -(220 + (seed % 40)), lineGap: seed % 3 ? 0 : 90, capHeight: 680 + (seed % 50), xHeight: 440 + (seed % 120) };
    })(),
    axes: f.variable
      ? [
          { tag: "wght", name: "Weight", min: 0.48, default: 1, max: 3.2 },
          { tag: "wdth", name: "Width", min: 0.62, default: 1, max: 1.3 },
        ]
      : [],
    instances: f.variable
      ? [
          { name: "Light", values: [["wght", 0.6], ["wdth", 1]] },
          { name: "Regular", values: [["wght", 1], ["wdth", 1]] },
          { name: "Bold", values: [["wght", 2], ["wdth", 1]] },
          { name: "Bold Condensed", values: [["wght", 2], ["wdth", 0.7]] },
        ]
      : [],
    format: "TrueType",
    fileSize: 120_000,
    license: "Demo license: free to use in this demonstration.",
    copyright: "© Demo Studio",
  };
}

// A small slice of the Google Fonts catalogue; the previews still come from Google.
const gf = (family: string, category: string, styles: string[], popularity: number, dateAdded: string, extra: Partial<GoogleFamily> = {}): GoogleFamily => ({
  family,
  category,
  styles,
  axes: [],
  designers: ["Demo Studio"],
  subsets: ["latin", "latin-ext"],
  popularity,
  dateAdded,
  lastModified: "2025-08-19",
  cjk: false,
  ...extra,
});
const weights = (from: number, to: number, italic = false) =>
  Array.from({ length: (to - from) / 100 + 1 }, (_, i) => String(from + i * 100)).flatMap((w) => (italic ? [w, `${w}i`] : [w]));
const googleFamilies: GoogleFamily[] = [
  gf("Inter", "Sans Serif", weights(100, 900, true), 3, "2017-01-26", { axes: [{ tag: "wght", min: 100, max: 900 }] }),
  gf("Roboto", "Sans Serif", weights(100, 900, true), 1, "2013-01-09", { axes: [{ tag: "wght", min: 100, max: 900 }] }),
  gf("Lora", "Serif", weights(400, 700, true), 40, "2011-10-26", { axes: [{ tag: "wght", min: 400, max: 700 }] }),
  gf("Playfair Display", "Serif", weights(400, 900, true), 25, "2012-02-15"),
  gf("Merriweather", "Serif", ["300", "300i", "400", "400i", "700", "700i", "900", "900i"], 18, "2011-04-27"),
  gf("Space Grotesk", "Sans Serif", weights(300, 700), 90, "2020-07-24"),
  gf("Fira Code", "Monospace", weights(300, 700), 120, "2019-12-12"),
  gf("JetBrains Mono", "Monospace", weights(100, 800, true), 110, "2020-11-18"),
  gf("Caveat", "Handwriting", weights(400, 700), 95, "2015-07-08"),
  gf("Dancing Script", "Handwriting", weights(400, 700), 70, "2010-12-08"),
  gf("Bebas Neue", "Display", ["400"], 50, "2019-10-04"),
  gf("Abril Fatface", "Display", ["400"], 200, "2011-12-07"),
  gf("Noto Sans JP", "Sans Serif", weights(100, 900), 15, "2018-03-01", { subsets: ["japanese", "latin"], cjk: true }),
];

const demoHosts = ["Pages", "Keynote", "Numbers", "Pixelmator Pro", "Word", "PowerPoint", "Excel"].map((name, i) => ({
  name, enabled: false, running: i % 3 === 0, available: true,
}));
const demoPlugins: PluginInstallState[] = [
  { id: "photoshop", name: "Photoshop", state: "installed", appFound: true, appRunning: false },
  { id: "illustrator", name: "Illustrator", state: "outdated", appFound: true, appRunning: true },
  { id: "after-effects", name: "After Effects", state: "absent", appFound: true, appRunning: false },
  { id: "sketch", name: "Sketch", state: "absent", appFound: false, appRunning: false },
];

// Insights: a conflict, a copy renamed by Finder, a protected system copy and a collection file.
const copy = (path: string, location: DuplicateCopy["location"], extra: Partial<DuplicateCopy> = {}): DuplicateCopy => ({
  path,
  faceIndex: 0,
  version: "Version 1.0",
  fileSize: 312_000,
  modified: Date.now() / 1000 - 86400 * 40,
  location,
  active: location === "user" || location === "system",
  scope: "none",
  trashable: location !== "system",
  kept: false,
  facesInFile: 1,
  otherFacesRedundant: true,
  ...extra,
});
let duplicates: DuplicateGroup[] = [
  {
    psName: "Inter-Regular",
    family: "Inter",
    style: "Regular",
    conflict: true,
    copies: [
      copy("/Users/demo/Typeshelf/Fonts/Inter/Inter-Regular.ttf", "library", { active: true, scope: "persistent", version: "Version 4.0", fileSize: 411_000 }),
      copy("/Users/demo/Library/Fonts/Inter-Regular.ttf", "user", { version: "Version 3.19" }),
    ],
  },
  {
    psName: "Lora-Regular",
    family: "Lora",
    style: "Regular",
    conflict: false,
    copies: [
      copy("/Users/demo/Typeshelf/Fonts/Lora/Lora-Regular.ttf", "library", { kept: true }),
      copy("/Users/demo/Typeshelf/Fonts/Lora/Lora-Regular 2.ttf", "library", { kept: true, version: "Version 2.0" }),
      copy("/Users/demo/Library/Fonts/Lora-Regular.ttf", "user"),
    ],
  },
  {
    psName: "Georgia",
    family: "Georgia",
    style: "Regular",
    conflict: true,
    copies: [
      copy("/Library/Fonts/Georgia.ttf", "system"),
      copy("/Users/demo/Library/Fonts/Georgia copy.ttc", "user", { facesInFile: 4, otherFacesRedundant: false }),
      copy("/Users/demo/Downloads/Georgia.ttf", "imported", { fileSize: 150_000 }),
    ],
  },
];
const insights = (): Insights => ({
  faces: 128,
  activeFaces: 94,
  groups: duplicates,
  extraCopies: duplicates.reduce((sum, g) => sum + g.copies.length - 1, 0),
  extraBytes: duplicates.reduce((sum, g) => sum + g.copies.slice(1).reduce((s, c) => s + c.fileSize, 0), 0),
  others: [
    { path: "/Users/demo/Library/Application Support/Adobe/CoreSync/plugins/livetype/.r/.1.otf", family: "Acumin Pro", style: "Regular", psName: "AcuminPro-Regular", source: "Adobe Fonts" },
    { path: "/Users/demo/Library/Application Support/Adobe/CoreSync/plugins/livetype/.r/.2.otf", family: "Acumin Pro", style: "Bold", psName: "AcuminPro-Bold", source: "Adobe Fonts" },
    { path: "/Volumes/Studio/Fonts/Brand.otf", family: "Brand Sans", style: "Regular", psName: "BrandSans-Regular", source: "Other" },
  ],
  auto: { fonts: 14, events: 31, total: 52 },
  merges: [{ suggested: "Inter", families: [{ name: "Inter", styles: 4 }, { name: "Inter Bold", styles: 1 }] }],
});

// The commands below keep working on one set of data: switching swaps what load_library answers.
const libraries: LibraryInfo[] = [
  { id: "main", name: "Typeshelf", path: "/Users/demo/Typeshelf.typeshelf", current: true, connected: true },
  { id: "team", name: "Team Fonts", path: "/Volumes/Studio/Team Fonts.typeshelf", current: false, connected: false },
  { id: "studio", name: "Studio Shared", path: "/Users/demo/Dropbox/Studio Shared.typeshelf", current: false, connected: true },
];
const viewOnly = new Set<string>();
const shelves = new Map<string, Pick<Library, "faces" | "collections" | "membership" | "tags" | "tagMembership" | "smartSets" | "notes">>([
  ["main", { faces, collections, membership, tags, tagMembership, smartSets, notes }],
  ["studio", { faces: faces.slice(), collections, membership, tags, tagMembership, smartSets, notes: {} }],
]);
const show = (id: string) => libraries.forEach((l) => (l.current = l.id === id));

const commands: Record<string, (a: any) => unknown> = {
  insights,
  merge_families: () => undefined,
  trash_copies: ({ paths }: { paths: string[] }) => {
    duplicates = duplicates
      .map((g) => ({ ...g, copies: g.copies.filter((c) => !paths.includes(c.path)) }))
      .filter((g) => g.copies.length > 1)
      .map((g) => ({ ...g, conflict: g.copies.filter((c) => c.active).length > 1 }));
    return [];
  },
  usage_recent: () => {
    const now = Math.floor(Date.now() / 1000);
    return faces.slice(0, 4).map((f, i) => ({
      psName: f.psName,
      family: f.family,
      kind: (["activated", "applied", "auto", "activated"] as const)[i],
      app: i === 1 ? "Photoshop" : i === 2 ? "Illustrator" : "",
      at: now - (i + 1) * 3 * 3600,
    }));
  },
  plugin_api_status: () => ({ port: 47391, enabled: true, listening: true, error: null }),
  font_preferences: () => null,
  plugin_api_config: ({ enabled }: { enabled: boolean }) => ({ port: 47391, enabled, listening: true, error: null }),
  plugins_list: () => demoPlugins,
  import_preview: () => ({ type1: 0 }),
  tray_config: () => null,
  autostart_get: () => false,
  autostart_set: () => null,
  migration_sources: () => [
    { id: "suitcase", name: "Suitcase Fusion", path: "/Users/demo/Library/Extensis/Suitcase Fusion", fonts: 1240, more: false },
    { id: "fontexplorer", name: "FontExplorer X", path: "/Users/demo/Library/Application Support/FontExplorer X", fonts: 50000, more: true },
  ],
  global_shortcut_set: () => null,
  // ?managed=1 shows a few settings as an organisation would impose them.
  managed_settings: () => (new URLSearchParams(location.search).get("managed") ? { google: "false", fontFormat: "otf", updateCheck: "false" } : {}),
  hosts_status: () => demoHosts,
  hosts_config: ({ enabled }: { enabled: string[] }) => demoHosts.map((h) => ({ ...h, enabled: enabled.includes(h.name) })),
  plugin_install: ({ id }: { id: string }) => {
    const plugin = demoPlugins.find((p) => p.id === id)!;
    plugin.state = "installed";
    return { plugin, restart: plugin.appRunning, debugMode: id === "illustrator" || id === "after-effects" };
  },
  plugin_uninstall: ({ id }: { id: string }) => {
    const plugin = demoPlugins.find((p) => p.id === id)!;
    plugin.state = "absent";
    return plugin;
  },
  // `?update` offers a newer version; `?update=manual` one that has to be downloaded.
  update_check: () => {
    const wanted = new URLSearchParams(location.search).get("update");
    return wanted === null
      ? null
      : { version: "0.2.0", currentVersion: "0.1.0", notes: "Demo", date: Date.now() / 1000, canInstall: wanted !== "manual" };
  },
  update_install: async ({ onProgress }: { onProgress: { id: number } }) => {
    for (let i = 1; i <= 10; i++) {
      await new Promise((resolve) => setTimeout(resolve, 250));
      callbacks.get(onProgress.id)?.({ index: i - 1, message: { done: i * 1_000_000, total: 10_000_000 } });
    }
    throw new Error("Demo mode cannot restart");
  },
  google_catalog: () => ({ fetchedAt: Date.now() / 1000, families: googleFamilies }),
  // Two of the families offered count as downloaded long ago; Google has changed one since.
  google_installed: () => [
    { family: googleFamilies[0].family, installed: "2024-03-02", latest: "2025-08-19", updateAvailable: true, bytes: 412_000 },
    { family: googleFamilies[1].family, installed: "2025-08-19", latest: "2025-08-19", updateAvailable: false, bytes: 1_380_000 },
  ],
  google_update: async () => {
    await new Promise((r) => setTimeout(r, 900));
    return { updated: 4, added: 0 };
  },
  google_download: async ({ family }: { family: string }) => {
    await new Promise((r) => setTimeout(r, 900));
    const g = googleFamilies.find((x) => x.family === family)!;
    const dir = `/Users/demo/Typeshelf/Fonts/Google Fonts/${family}`;
    const added = g.styles.map((key) => {
      const italic = key.endsWith("i");
      const weight = Number(italic ? key.slice(0, -1) : key);
      return face(`${dir}/${family}-${weight}${italic ? "Italic" : ""}.ttf`, family, `${weight}${italic ? " Italic" : ""}`, {
        weight,
        italic,
        classification: g.category === "Serif" ? "serif" : g.category === "Monospace" ? "mono" : g.category === "Handwriting" ? "script" : g.category === "Display" ? "display" : "sans",
        designer: g.designers[0],
        addedAt: Date.now() / 1000,
      });
    });
    faces.push(...added);
    return { summary: { imported: added.length, versions: 0, skipped: 0, failures: [] }, paths: added.map((f) => f.path) };
  },
  load_library: (): Library => {
    const current = libraries.find((l) => l.current)!;
    const content = shelves.get(current.id)!;
    const shared = current.path.includes("/Dropbox/");
    return {
      id: current.id,
      name: current.name,
      root: current.path,
      readOnly: viewOnly.has(current.id),
      connected: true,
      waiting: false,
      viewOnlyChoice: viewOnly.has(current.id),
      sharedBy: shared ? "Dropbox" : null,
      lastChange: shared ? { device: "Studio iMac", at: Date.now() / 1000 - 3600 } : null,
      ...content,
      activation,
      autoActivated: [faces[4].path],
      fontsDir: `${current.path}/Fonts`,
    };
  },
  list_libraries: () => libraries,
  create_library: ({ path }: { path: string }) => {
    const name = path.replace(/^.*\//, "").replace(/\.typeshelf$/, "");
    const id = `lib${libraries.length + 1}`;
    shelves.set(id, { faces: [], collections: [], membership: {}, tags: [], tagMembership: {}, smartSets: [], notes: {} });
    libraries.push({ id, name, path, current: false, connected: true });
    show(id);
  },
  localize_defaults: () => 0,
  set_menu_labels: () => undefined,
  open_library: () => ({ duplicateOf: null }),
  switch_library: ({ id }: { id: string }) => show(id),
  move_library: ({ id, parent }: { id: string; parent: string }) =>
    libraries.filter((l) => l.id === id).forEach((l) => (l.path = `${parent}/${l.name}.typeshelf`)),
  forget_library: ({ id }: { id: string }) => void libraries.splice(libraries.findIndex((l) => l.id === id), 1),
  take_pending_open: () => [],
  take_pending_import: () => [],
  set_view_only: ({ id, enabled }: { id: string; enabled: boolean }) => void (enabled ? viewOnly.add(id) : viewOnly.delete(id)),
  sync_library: () => false,
  deactivate_all: () => {
    for (const path of Object.keys(activation)) delete activation[path];
    return [];
  },
  system_fonts: () => systemFaces,
  // Referencing installed fonts (favourite, tag, collection) records them in the library.
  import_paths: ({ paths }: { paths: string[] }) => {
    const known = new Set(faces.map((f) => f.psName));
    const added = systemFaces.filter((f) => paths.includes(f.path) && !known.has(f.psName));
    faces.push(...added.map((f) => ({ ...f, id: `demo-${++n}`, addedAt: Date.now() / 1000 })));
    return { imported: added.length, versions: 0, skipped: paths.length - added.length, blocked: [], switched: 0, failures: [], unsupported: [], collections: 0 };
  },
  remove_families: ({ families }: { families: string[] }) => {
    for (let i = faces.length - 1; i >= 0; i--) if (families.includes(faces[i].family)) faces.splice(i, 1);
    return [];
  },
  use_version: ({ id, path }: { id: string; path: string }) => {
    const face = faces.find((f) => f.id === id)!;
    const version = face.versions!.find((v) => v.path === path)!;
    const old = { path: face.path, faceIndex: face.faceIndex, version: face.version, available: face.available, importedOn: face.importedOn };
    face.versions = [...face.versions!.filter((v) => v !== version), old];
    Object.assign(face, version);
    return [];
  },
  remove_version: ({ id, path }: { id: string; path: string }) => {
    const face = faces.find((f) => f.id === id)!;
    face.versions = face.versions!.filter((v) => v.path !== path);
    return [];
  },
  set_activation: ({ paths, scope }: { paths: string[]; scope: Scope }) => {
    for (const p of paths) scope === "none" ? delete activation[p] : (activation[p] = scope);
    return [];
  },
  // The demo keeps one state per file, so every style of a collection goes together.
  set_faces_activation: ({ faces, scope }: { faces: { path: string; faceIndex: number }[]; scope: Scope }) =>
    commands.set_activation({ paths: faces.map((f) => f.path), scope }),
  set_starred: ({ family, starred }: { family: string; starred: boolean }) =>
    familyFaces([family]).forEach((f) => (f.starred = starred)),
  set_note: ({ family, note }: { family: string; note: string }) => {
    const shelf = shelves.get(libraries.find((l) => l.current)!.id)!;
    if (note.trim()) shelf.notes[family] = note.trim();
    else delete shelf.notes[family];
  },
  create_collection: ({ name }: { name: string }) => {
    const id = `c${collections.length + 1}`;
    collections.push({ id, name, createdAt: 0, parent: null });
    return id;
  },
  rename_collection: ({ id, name }: { id: string; name: string }) =>
    collections.filter((c) => c.id === id).forEach((c) => (c.name = name)),
  move_collection: ({ id, parent }: { id: string; parent: string | null }) => {
    for (let at = parent; at; at = collections.find((c) => c.id === at)?.parent ?? null) {
      if (at === id) throw "A collection cannot go inside itself";
    }
    collections.filter((c) => c.id === id).forEach((c) => (c.parent = parent));
  },
  delete_collection: ({ id }: { id: string }) => {
    const gone = collections.find((c) => c.id === id);
    collections.filter((c) => c.parent === id).forEach((c) => (c.parent = gone?.parent ?? null));
    collections.splice(collections.findIndex((c) => c.id === id), 1);
  },
  add_to_collection: ({ id, families }: { id: string; families: string[] }) => {
    membership[id] = [...new Set([...(membership[id] ?? []), ...familyFaces(families).map((f) => f.id)])];
  },
  remove_from_collection: ({ id, families }: { id: string; families: string[] }) => {
    const ids = new Set(familyFaces(families).map((f) => f.id));
    membership[id] = (membership[id] ?? []).filter((x) => !ids.has(x));
  },
  create_tag: ({ name, color, rule }: { name: string; color: string; rule: string | null }) => {
    const id = `t${tags.length + 1}`;
    tags.push({ id, name, color, rule, createdAt: 0, parent: null });
    return id;
  },
  update_tag: ({ id, name, color, rule }: { id: string; name: string; color: string; rule: string | null }) =>
    tags.filter((t) => t.id === id).forEach((t) => Object.assign(t, { name, color, rule })),
  move_tag: ({ id, parent }: { id: string; parent: string | null }) => {
    for (let at = parent; at; at = tags.find((t) => t.id === at)?.parent ?? null) {
      if (at === id) throw "A tag cannot go inside itself";
    }
    tags.filter((t) => t.id === id).forEach((t) => (t.parent = parent));
  },
  delete_tag: ({ id }: { id: string }) => {
    const gone = tags.find((t) => t.id === id);
    tags.filter((t) => t.parent === id).forEach((t) => (t.parent = gone?.parent ?? null));
    tags.splice(tags.findIndex((t) => t.id === id), 1);
  },
  set_tagged: ({ id, families, tagged }: { id: string; families: string[]; tagged: boolean }) => {
    const ids = familyFaces(families).map((f) => f.id);
    const current = new Set(tagMembership[id] ?? []);
    ids.forEach((x) => (tagged ? current.add(x) : current.delete(x)));
    tagMembership[id] = [...current];
  },
  create_smart_set: ({ name, query }: { name: string; query: string }) => {
    const id = `s${Date.now()}`;
    smartSets.push({ id, name, query, createdAt: 0 });
    return id;
  },
  update_smart_set: ({ id, name, query }: { id: string; name: string; query: string }) =>
    smartSets.filter((s) => s.id === id).forEach((s) => Object.assign(s, { name, query })),
  delete_smart_set: ({ id }: { id: string }) => void smartSets.splice(smartSets.findIndex((s) => s.id === id), 1),
  face_details: ({ id }: { id: string }) => details(id),
  // A rounded shape stands for the glyph: a contour and a counter, with points on and off the curve.
  icon_glyphs: () =>
    Array.from({ length: 60 }, (_, i) => ({
      glyphId: i + 1,
      codepoint: 0x21 + i,
      name: ["home", "search", "star", "heart", "gear", "trash"][i % 6] + (i >= 6 ? `-${Math.floor(i / 6)}` : ""),
      ligatures: i % 3 === 0 ? [["home", "search", "star", "heart", "gear", "trash"][i % 6] + (i >= 6 ? `_${Math.floor(i / 6)}` : "")] : [],
    })),
  glyph_outline_by_id: ({ glyph }: { glyph: number }) => commands.glyph_outline({ character: glyph }),
  glyph_outline: ({ character }: { character: number }) => {
    const k = 0.55;
    const ring = (r: number) => `M${-r} 0C${-r} ${r * k} ${-r * k} ${r} 0 ${r}C${r * k} ${r} ${r} ${r * k} ${r} 0C${r} ${-r * k} ${r * k} ${-r} 0 ${-r}C${-r * k} ${-r} ${-r} ${-r * k} ${-r} 0Z`;
    const at = (d: string, dx: number, dy: number) => d.replace(/(-?[\d.]+) (-?[\d.]+)/g, (_, x, y) => `${+x + dx} ${+y + dy}`);
    const [outer, inner] = [at(ring(300), 330, 300), at(ring(170), 330, 300)];
    const points = [...[300, 170].flatMap((r) => [[-r, 0], [r, 0], [0, r], [0, -r]].map(([x, y]) => ({ x: x + 330, y: y + 300, on: true })))];
    return {
      glyphId: character & 0xff,
      name: character > 0x7f ? `uni${character.toString(16).toUpperCase().padStart(4, "0")}` : String.fromCharCode(character),
      path: outer + inner,
      points,
      handles: [],
      advance: 660,
      bounds: [30, 0, 630, 600],
      metrics: { unitsPerEm: 1000, ascender: 900, descender: -200, lineGap: 0, capHeight: 700, xHeight: 500 },
    };
  },
  // The demo fonts cover Latin: anything else in the text counts as missing.
  missing_characters: ({ requests }: { requests: [string, string][] }) =>
    requests.map(([, text]) => [...new Set([...text].map((c) => c.codePointAt(0)!).filter((c) => c > 0x20 && !(c < 0x7f || (c >= 0xc0 && c < 0x180))))]),
  // Demo heuristic: Latin-script samples are supported, other scripts are not.
  language_support: ({ samples }: { samples: string[] }) =>
    samples.map((t) => [...t].every((c) => !/\p{L}/u.test(c) || /\p{Script=Latin}/u.test(c))),
};

let callbackId = 0;
const callbacks = new Map<number, (event: unknown) => void>();
const listeners = new Map<string, number>();

/** The artboard of the demo design, without its title. */
const POSTER = `data:image/svg+xml,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 900 700"><rect width="900" height="700" fill="#f2bf2c"/><circle cx="700" cy="400" r="100" fill="#e8452c"/><path d="M0 520q225-90 450 0t450 0v180H0z" fill="#2438c8"/><path d="M0 590q225-70 450 0t450 0v110H0z" fill="#141f78"/></svg>',
)}`;

/** A Photoshop that answers every command shortly after it is sent. */
let commandId = 0;
function answer(kind: BridgeResult["kind"]): number {
  const id = ++commandId;
  const selection: DesignSelection = {
    text: "Summer Sounds\nLive at the harbour",
    font: "Georgia-Bold",
    size: 72,
    color: "#1b2a8a",
    tracking: 20,
    leading: 76,
    align: "center",
    case: "smallCaps",
    features: ["onum", "liga 0"],
    scaleX: 0.9,
    scaleY: 1,
    stroke: { color: "#ffffff", width: 1.5 },
    shadow: { color: "#e8a13a", x: 3, y: 3, blur: 2 },
    approximate: ["warp"],
    frame: { x: 110, y: 90, width: 680, height: 160, rotation: 0, wrap: false },
    artboard: { width: 900, height: 700 },
    backdrop: { id: 1 },
    count: 1,
  };
  const payload: BridgeResult = {
    client: "Photoshop",
    id,
    kind,
    ok: true,
    error: null,
    count: 1,
    selection: kind === "selection" ? selection : null,
  };
  setTimeout(() => callbacks.get(listeners.get("bridge-result") ?? 0)?.({ event: "bridge-result", id: 0, payload }), 300);
  return id;
}
Object.assign(commands, {
  // ?apps=0 or ?apps=2 shows the design button without an application, or with two.
  bridge_apps: () =>
    [
      { name: "Photoshop", document: "Poster.psd", can: ["apply", "selection"] },
      { name: "Illustrator", document: "Logo.ai", can: ["apply", "selection"] },
    ].slice(0, Number(new URLSearchParams(location.search).get("apps") ?? 1)),
  // ?document=1 sends the card of a document, as a plugin would.
  document_reports: () => [report],
  document_activate: ({ names, google }: { names: string[]; google: boolean }) => {
    for (const f of report.fonts) {
      if (names.length && !names.includes(f.name)) continue;
      if (f.state === "inactive" || f.state === "otherVersion") Object.assign(f, { state: "activated", source: "library", version: f.wantedVersion ?? f.version });
      else if (f.state === "missing" && google) Object.assign(f, { state: "activated", source: "google" });
    }
    report.updatedAt = Date.now() / 1000;
  },
  bridge_apply: () => answer("apply"),
  bridge_drop: () => null,
  bridge_request_selection: () => answer("selection"),
});

const documentFont = (name: string, state: string, more: object = {}) => ({
  name, state, family: null, version: null, wantedVersion: null, replaced: null, source: null, inLibrary: false, message: null, ...more,
});
const demoDocument = {
  open: true,
  activated: false,
  report: {
    client: "Illustrator",
    document: "Poster.ai",
    updatedAt: 0,
    fonts: [
      documentFont("ClientBrand-Black", "missing"),
      documentFont("Lora-Bold", "otherVersion", { version: "Version 2.100", wantedVersion: "Version 3.000", family: "Lora" }),
      documentFont("Inter-Regular", "activated", { version: "4.000", source: "library", replaced: "3.019", family: "Inter" }),
      documentFont("Helvetica", "available", { version: "17.0" }),
    ],
  },
};

(window as any).__TAURI_INTERNALS__ = {
  metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
  transformCallback: (callback: (event: unknown) => void) => {
    callbacks.set(++callbackId, callback);
    return callbackId;
  },
  // `<library id>~<face id>`, as the real protocol expects.
  convertFileSrc: (id: string, protocol: string) => (protocol === "tsdesign" ? POSTER : `/@fs${previewPath(id.split("~")[1])}`),
  invoke: async (cmd: string, args: unknown) => {
    // Dialogs have no window in a plain browser: use the browser's own confirm.
    if (cmd === "plugin:dialog|message") {
      const { message, buttons } = args as { message: string; buttons?: { OkCancelCustom?: [string, string] } };
      const [ok, cancel] = buttons?.OkCancelCustom ?? ["Ok", "Cancel"];
      return window.confirm(message) ? ok : cancel;
    }
    if (cmd === "plugin:dialog|save" || cmd === "plugin:dialog|open") return window.prompt("Path", "/Users/demo/My library.typeshelf");
    if (cmd === "plugin:event|listen") {
      const { event, handler } = args as { event: string; handler: number };
      listeners.set(event, handler);
      if (event === "document-fonts" && new URLSearchParams(location.search).has("document")) {
        setTimeout(() => callbacks.get(handler)?.({ event, id: 0, payload: demoDocument }), 600);
      }
    }
    if (cmd === "plugin:app|version") return "0.1.0";
    if (cmd.startsWith("plugin:")) return ++callbackId;
    const handler = commands[cmd];
    if (!handler) throw new Error(`Unknown command in demo mode: ${cmd}`);
    return structuredClone(await handler(args));
  },
};
