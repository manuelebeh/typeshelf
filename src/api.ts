import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";
import type { GlyphOutline } from "./outline";

/** A newer release, as the backend found it. */
export interface UpdateInfo {
  version: string;
  currentVersion: string;
  notes: string | null;
  /** Seconds since 1970. */
  date: number | null;
  /** False when this copy cannot replace itself (a .deb or .rpm): the interface links to the release. */
  canInstall: boolean;
}

export interface UpdateProgress {
  done: number;
  total: number | null;
}

export type Scope = "none" | "temporary" | "persistent";

/** What a font file measures to (see src-tauri/src/traits.rs). Absent until the file was measured. */
export interface Traits {
  /** sans, serif, slab, mono, script, display, symbol or other. */
  category: string;
  /** The finer class inside `category`. */
  subclass: string | null;
  /** x-height over cap height. */
  xHeight: number | null;
  /** Thickest over thinnest stroke of the "o". */
  contrast: number | null;
  /** lining, oldstyle, tabular. */
  figures: string[];
  /** upright, italic or backslant. */
  slant: string;
  /** truetype, cff, cff2 or other. */
  technology: string;
  color: boolean;
  /** ttf, otf, ttc or otc. */
  format: string;
  scripts: string[];
}

/** One symbol of an icon font. */
export interface IconGlyph {
  glyphId: number;
  codepoint: number | null;
  name: string | null;
  ligatures: string[];
}

export interface Face {
  id: string;
  path: string;
  faceIndex: number;
  psName: string;
  family: string;
  style: string;
  fullName: string;
  weight: number;
  /** usWidthClass, 1 to 9. */
  width: number;
  italic: boolean;
  mono: boolean;
  classification: string;
  traits?: Traits | null;
  version: string | null;
  designer: string | null;
  manufacturer: string | null;
  glyphCount: number;
  variable: boolean;
  /** GSUB and GPOS feature tags. */
  features: string[];
  starred: boolean;
  addedAt: number;
  /** The file can be found on this computer. */
  available: boolean;
  /** The other computer that imported a file kept outside the library. */
  importedOn: string | null;
  /** Other versions of this font the library keeps. The fields above are the default one. */
  versions?: FaceVersion[];
  /** Interface only: the installed copy shown in place of a library file that is not here. */
  previewId?: string;
}

export interface FaceVersion {
  path: string;
  faceIndex: number;
  version: string | null;
  available: boolean;
  importedOn: string | null;
}

export interface Collection {
  id: string;
  name: string;
  createdAt: number;
  /** The collection this one sits in, null at the top. */
  parent: string | null;
}

export interface Tag {
  id: string;
  name: string;
  color: string;
  /** JSON rule for smart tags, null for manual tags. */
  rule: string | null;
  createdAt: number;
  /** The tag this one sits in, null at the top. */
  parent: string | null;
}

export interface SmartSet {
  id: string;
  name: string;
  /** JSON of the saved scope, search and filters (see filters.ts). */
  query: string;
  createdAt: number;
}

export interface LibraryInfo {
  id: string;
  name: string;
  /** The package folder. */
  path: string;
  current: boolean;
  /** The folder can be reached. */
  connected: boolean;
}

export interface OpenOutcome {
  /** Set when nothing was opened: the folder is a copy of the library at this path. */
  duplicateOf: string | null;
}

export interface Library {
  id: string;
  name: string;
  /** The package folder. */
  root: string;
  readOnly: boolean;
  /** The folder can be reached. Otherwise this is what was last seen. */
  connected: boolean;
  /** Part of the library has not arrived on this computer yet. */
  waiting: boolean;
  /** This computer chose to only read it. */
  viewOnlyChoice: boolean;
  /** The sync service sharing the folder, `"drive"` for an external or network drive, or null. */
  sharedBy: string | null;
  /** The latest change made on another computer. */
  lastChange: { device: string; at: number } | null;
  faces: Face[];
  collections: Collection[];
  membership: Record<string, string[]>;
  tags: Tag[];
  tagMembership: Record<string, string[]>;
  smartSets: SmartSet[];
  /** family name → note */
  notes: Record<string, string>;
  activation: Record<string, Scope>;
  /** The files (named like `activation` names them) a plugin turned on by itself. */
  autoActivated: string[];
  fontsDir: string;
}

export interface ImportSummary {
  imported: number;
  /** Other versions of fonts already there. */
  versions: number;
  skipped: number;
  /** Files kept out because they come from the web (browser caches, web-font folders). */
  blocked: string[];
  /** Entries whose default copy now is the same version in the preferred format. */
  switched: number;
  failures: string[];
  /** Fonts of a format Typeshelf does not read (EOT, bitmap fonts…), left out. */
  unsupported: string[];
  /** Collections made from the folders imported. */
  collections: number;
}

export interface Axis {
  tag: string;
  name: string;
  min: number;
  default: number;
  max: number;
}

/** Vertical measures of a style, in font units (`unitsPerEm` to the em). */
export interface FaceMetrics {
  unitsPerEm: number;
  ascender: number;
  descender: number;
  lineGap: number;
  capHeight: number;
  xHeight: number;
}

/** A named point of a variable font: a value for each axis tag. */
export interface Instance {
  name: string;
  values: [string, number][];
}

export interface FaceDetails {
  characters: number[];
  charactersTruncated: boolean;
  features: string[];
  axes: Axis[];
  instances: Instance[];
  metrics: FaceMetrics;
  format: string;
  fileSize: number;
  license: string | null;
  copyright: string | null;
}

export interface DuplicateCopy {
  path: string;
  faceIndex: number;
  version: string | null;
  fileSize: number;
  modified: number;
  location: "library" | "imported" | "user" | "system";
  active: boolean;
  scope: Scope;
  trashable: boolean;
  /** A version the library keeps on purpose. */
  kept: boolean;
  facesInFile: number;
  /** Every font of the file also exists in another file. */
  otherFacesRedundant: boolean;
}

export interface DuplicateGroup {
  psName: string;
  family: string;
  style: string;
  copies: DuplicateCopy[];
  conflict: boolean;
}

/** The last time a font was used on this computer. */
export interface FontUsage {
  psName: string;
  family: string;
  /** Turned on by hand, turned on because a document asked, or applied in an application. */
  kind: "activated" | "auto" | "applied";
  /** The application concerned; empty for Typeshelf itself. */
  app: string;
  /** Seconds since 1970. */
  at: number;
}

/** A font that another application activated. */
export interface OtherFont {
  path: string;
  family: string;
  style: string;
  psName: string;
  /** The application it seems to come from, from where the file is ("Adobe Fonts", "Other"…). */
  source: string;
}

/** Families of the library that look like pieces of one. */
export interface MergeGroup {
  /** The name that suits best, to start from. */
  suggested: string;
  families: { name: string; styles: number }[];
}

export interface Insights {
  faces: number;
  activeFaces: number;
  groups: DuplicateGroup[];
  extraCopies: number;
  extraBytes: number;
  others: OtherFont[];
  /** Fonts turned on for documents lately. */
  auto: { fonts: number; events: number; total: number };
  merges: MergeGroup[];
}

export interface GoogleFamily {
  family: string;
  category: string;
  styles: string[];
  axes: { tag: string; min: number; max: number }[];
  designers: string[];
  subsets: string[];
  popularity: number;
  dateAdded: string;
  /** When Google last changed the family; empty in a catalogue cached before it was kept. */
  lastModified: string;
  cjk: boolean;
}

/** A Google family in the library, compared with the catalogue. */
export interface GoogleInstalled {
  family: string;
  installed: string;
  latest: string;
  updateAvailable: boolean;
  bytes: number;
}

export interface GoogleCatalog {
  fetchedAt: number;
  families: GoogleFamily[];
}

export interface PluginApiStatus {
  port: number;
  enabled: boolean;
  listening: boolean;
  error: string | null;
}

export interface MigrationSource {
  id: string;
  name: string;
  path: string;
  fonts: number;
  /** More than `fonts`: the count stopped. */
  more: boolean;
}

export interface HostState {
  name: string;
  enabled: boolean;
  running: boolean;
  available: boolean;
}

export interface PluginInstallState {
  id: string;
  name: string;
  state: "installed" | "outdated" | "absent";
  appFound: boolean;
  appRunning: boolean;
}

export interface PluginInstallOutcome {
  plugin: PluginInstallState;
  restart: boolean;
  /** Where the plugin was copied (Figma imports it from there). */
  path: string;
  debugMode: boolean;
}

/** One font of a document open in a design application. */
export interface DocumentFont {
  name: string;
  state: "available" | "activated" | "inactive" | "missing" | "otherVersion" | "error";
  family: string | null;
  /** Of the copy in use, or of the one that would be. */
  version: string | null;
  wantedVersion: string | null;
  /** Version turned off so that the right one could be used. */
  replaced: string | null;
  source: "library" | "google" | null;
  inLibrary: boolean;
  message: string | null;
}

export interface DocumentReport {
  client: string;
  document: string | null;
  fonts: DocumentFont[];
  updatedAt: number;
}

/** A plugin reported or activated the fonts of a document. */
export interface DocumentChange {
  report: DocumentReport;
  /** Something not shown yet: the card opens on its own. */
  open: boolean;
  /** Fonts were turned on or off. */
  activated: boolean;
}

/** A design application whose Typeshelf plugin is running. */
export interface ConnectedApp {
  name: string;
  document: string | null;
  can: ("apply" | "selection")[];
}

/** The text selected in a design application, with the style of its first character. */
export interface DesignSelection {
  text: string;
  /** PostScript name. */
  font: string | null;
  size: number | null;
  /** `#rrggbb`. */
  color: string | null;
  /** Thousandths of an em. */
  tracking: number | null;
  /** Between baselines, in the unit of `size`; null when automatic. */
  leading: number | null;
  align: "left" | "center" | "right" | "justify" | null;
  case: "upper" | "smallCaps" | "allSmallCaps" | null;
  /** OpenType settings: `smcp`, or `liga 0` to turn one off. */
  features: string[];
  /** Glyph scaling, 1 being unscaled. */
  scaleX: number | null;
  scaleY: number | null;
  /** `width` is how far the outline shows beyond the letters, in the unit of `size`. */
  stroke: { color: string; width: number } | null;
  /** In the unit of `size`. */
  shadow: { color: string; x: number; y: number; blur: number } | null;
  /** What the preview cannot reproduce. */
  approximate: ("warp" | "effects" | "path" | "mixed")[];
  /** The box of the text, from the top left of its artboard, in the unit of `size`; with `artboard`. */
  frame: { x: number; y: number; width: number; height: number; rotation: number; wrap: boolean } | null;
  artboard: { width: number; height: number } | null;
  /** A picture of the artboard without the selected text, see `backdropURL`. */
  backdrop: { id: number } | null;
  count: number;
}

/** What a plugin answered, or a selection it sent on its own (`id` is then null). */
export interface BridgeResult {
  client: string;
  id: number | null;
  kind: "apply" | "selection";
  ok: boolean;
  error: string | null;
  count: number;
  selection: DesignSelection | null;
}

export const api = {
  insights: (refresh: boolean) => invoke<Insights>("insights", { refresh }),
  mergeFamilies: (families: string[], into: string) => invoke<void>("merge_families", { families, into }),
  trashCopies: (paths: string[]) => invoke<string[]>("trash_copies", { paths }),
  loadLibrary: () => invoke<Library>("load_library"),
  listLibraries: () => invoke<LibraryInfo[]>("list_libraries"),
  createLibrary: (path: string, names: Record<string, string>) => invoke<void>("create_library", { path, names }),
  /** Rename the default collections and tags of a still-empty library into the interface language. */
  /** The texts of the menu bar (macOS), in the interface language. */
  setMenuLabels: (labels: Record<string, string>) => invoke<void>("set_menu_labels", { labels }),
  localizeDefaults: (names: Record<string, string>) => invoke<number>("localize_defaults", { names }),
  openLibrary: (path: string, asCopy: boolean) => invoke<OpenOutcome>("open_library", { path, asCopy }),
  switchLibrary: (id: string) => invoke<void>("switch_library", { id }),
  moveLibrary: (id: string, parent: string) => invoke<void>("move_library", { id, parent }),
  forgetLibrary: (id: string) => invoke<void>("forget_library", { id }),
  setViewOnly: (id: string, enabled: boolean) => invoke<void>("set_view_only", { id, enabled }),
  syncLibrary: () => invoke<boolean>("sync_library"),
  takePendingOpen: () => invoke<string[]>("take_pending_open"),
  deactivateAll: () => invoke<string[]>("deactivate_all"),
  systemFonts: () => invoke<Face[]>("system_fonts"),
  importPaths: (paths: string[], copy: boolean, collections = false, convertType1 = true) =>
    invoke<ImportSummary>("import_paths", { paths, copy, collections, convertType1 }),
  /** What an import would convert: asked about before it starts. */
  importPreview: (paths: string[]) => invoke<{ type1: number }>("import_preview", { paths }),
  takePendingImport: () => invoke<string[]>("take_pending_import"),
  removeFamilies: (families: string[]) => invoke<string[]>("remove_families", { families }),
  setActivation: (paths: string[], scope: Scope) => invoke<string[]>("set_activation", { paths, scope }),
  /** Turns styles on or off: the styles of a collection that are not asked for stay as they are. */
  setFacesActivation: (faces: { path: string; faceIndex: number }[], scope: Scope) =>
    invoke<string[]>("set_faces_activation", { faces, scope }),
  /** The last use of each font within `days`, most recent first. */
  usageRecent: (days: number) => invoke<FontUsage[]>("usage_recent", { days }),
  setStarred: (family: string, starred: boolean) => invoke<void>("set_starred", { family, starred }),
  setNote: (family: string, note: string) => invoke<void>("set_note", { family, note }),
  createCollection: (name: string) => invoke<string>("create_collection", { name }),
  renameCollection: (id: string, name: string) => invoke<void>("rename_collection", { id, name }),
  moveCollection: (id: string, parent: string | null) => invoke<void>("move_collection", { id, parent }),
  moveTag: (id: string, parent: string | null) => invoke<void>("move_tag", { id, parent }),
  deleteCollection: (id: string) => invoke<void>("delete_collection", { id }),
  addToCollection: (id: string, families: string[]) => invoke<void>("add_to_collection", { id, families }),
  removeFromCollection: (id: string, families: string[]) =>
    invoke<void>("remove_from_collection", { id, families }),
  createTag: (name: string, color: string, rule: string | null) => invoke<string>("create_tag", { name, color, rule }),
  updateTag: (id: string, name: string, color: string, rule: string | null) =>
    invoke<void>("update_tag", { id, name, color, rule }),
  deleteTag: (id: string) => invoke<void>("delete_tag", { id }),
  setTagged: (id: string, families: string[], tagged: boolean) => invoke<void>("set_tagged", { id, families, tagged }),
  createSmartSet: (name: string, query: string) => invoke<string>("create_smart_set", { name, query }),
  updateSmartSet: (id: string, name: string, query: string) => invoke<void>("update_smart_set", { id, name, query }),
  deleteSmartSet: (id: string) => invoke<void>("delete_smart_set", { id }),
  useVersion: (id: string, path: string, faceIndex: number) => invoke<string[]>("use_version", { id, path, faceIndex }),
  removeVersion: (id: string, path: string, faceIndex: number) => invoke<string[]>("remove_version", { id, path, faceIndex }),
  faceDetails: (id: string) => invoke<FaceDetails>("face_details", { id }),
  googleCatalog: (refresh: boolean) => invoke<GoogleCatalog>("google_catalog", { refresh }),
  googleInstalled: () => invoke<GoogleInstalled[]>("google_installed"),
  googleUpdate: (family: string) => invoke<{ updated: number; added: number }>("google_update", { family }),
  googleDownload: (family: string) =>
    invoke<{ summary: ImportSummary; paths: string[] }>("google_download", { family }),
  /** Preferred format of a font that exists in several, and whether web fonts are kept out. */
  fontPreferences: (format: string, blockWeb: boolean) => invoke<void>("font_preferences", { format, blockWeb }),
  pluginApiStatus: () => invoke<PluginApiStatus>("plugin_api_status"),
  pluginApiConfig: (enabled: boolean, google: boolean, family: boolean, ask: boolean) =>
    invoke<PluginApiStatus>("plugin_api_config", { enabled, google, family, ask }),
  /** The icon in the menu bar, with the texts of its menu; closing the window then only hides it. */
  trayConfig: (enabled: boolean, labels: { show: string; deactivate: string; quit: string; temporary: string }) =>
    invoke<void>("tray_config", { enabled, labels }),
  autostartGet: () => invoke<boolean>("autostart_get"),
  autostartSet: (enabled: boolean) => invoke<void>("autostart_set", { enabled }),
  /** Font stores other managers left on this computer (Suitcase Fusion, FontExplorer X). */
  migrationSources: () => invoke<MigrationSource[]>("migration_sources"),
  /** The key combination that brings Typeshelf forward from any application; `null` turns it off. */
  globalShortcutSet: (accelerator: string | null) => invoke<void>("global_shortcut_set", { accelerator }),
  /** Applications Typeshelf scripts itself (macOS): Pages, Keynote, Word… */
  /** Settings imposed by the organisation (configuration profile, policy registry key or file), by name. */
  managedSettings: () => invoke<Record<string, string>>("managed_settings"),
  hostsStatus: () => invoke<HostState[]>("hosts_status"),
  hostsConfig: (enabled: string[]) => invoke<HostState[]>("hosts_config", { enabled }),
  pluginsList: () => invoke<PluginInstallState[]>("plugins_list"),
  pluginInstall: (id: string) => invoke<PluginInstallOutcome>("plugin_install", { id }),
  pluginUninstall: (id: string) => invoke<PluginInstallState>("plugin_uninstall", { id }),
  documentReports: () => invoke<DocumentReport[]>("document_reports"),
  /** Turns on fonts of a document's card (every one still to activate when `names` is empty). */
  documentActivate: (client: string, document: string | null, names: string[], google: boolean) =>
    invoke<void>("document_activate", { client, document, names, google }),
  bridgeApps: () => invoke<ConnectedApp[]>("bridge_apps"),
  bridgeApply: (client: string, psName: string) => invoke<number>("bridge_apply", { client, psName }),
  /** A font let go outside the window: the application under the pointer gets it, when it has a plugin. `null` elsewhere. */
  bridgeDrop: (psName: string) => invoke<{ client: string; id: number } | null>("bridge_drop", { psName }),
  bridgeRequestSelection: (client: string) => invoke<number>("bridge_request_selection", { client }),
  /** The symbols of an icon font: characters, names and the words ligatures turn into them. */
  iconGlyphs: (id: string) => invoke<IconGlyph[]>("icon_glyphs", { id }),
  glyphOutlineById: (id: string, glyph: number) => invoke<GlyphOutline>("glyph_outline_by_id", { id, glyph }),
  glyphOutline: (id: string, character: number) => invoke<GlyphOutline>("glyph_outline", { id, character }),
  languageSupport: (id: string, samples: string[]) => invoke<boolean[]>("language_support", { id, samples }),
  /** For each (face id, text), the characters of the text the face has no glyph for. */
  missingCharacters: (requests: [string, string][]) => invoke<number[][]>("missing_characters", { requests }),
  updateCheck: () => invoke<UpdateInfo | null>("update_check"),
  /** Downloads and installs the update found by the last check, then restarts the app. */
  updateInstall: (onProgress: (progress: UpdateProgress) => void) => {
    const channel = new Channel<UpdateProgress>();
    channel.onmessage = onProgress;
    return invoke<void>("update_install", { onProgress: channel });
  },
};

/** URL served by the Rust `tsdesign` protocol for the picture of an artboard. */
export const backdropURL = (id: number) => convertFileSrc(String(id), "tsdesign");

/** URL served by the Rust `tsfont` protocol for one face of the open library or of the system. */
export const fontURL = (libraryId: string, faceId: string) => convertFileSrc(`${libraryId}~${faceId}`, "tsfont");
