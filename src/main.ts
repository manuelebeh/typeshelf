import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import { getVersion } from "@tauri-apps/api/app";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { COMPARE_COLORS, COMPARE_MAX, compareSvgs, metricsTable, type Compared, type CompareMode } from "./compare";
import { accelerator, display, displayAccelerator, find, SHORTCUTS } from "./shortcuts";
import { api, backdropURL, type BridgeResult, type ConnectedApp, type DesignSelection, type Face, type FaceVersion, type IconGlyph, type FaceDetails, type Instance, type GoogleCatalog, type GoogleFamily, type GoogleInstalled, type DuplicateCopy, type DuplicateGroup, type Collection, type Insights, type Library, type LibraryInfo, type DocumentChange, type DocumentFont, type FontUsage, type DocumentReport, type HostState, type MigrationSource, type PluginApiStatus, type PluginInstallState, type Scope, type UpdateInfo, type SmartSet, type Tag } from "./api";
import {
  categoryLabel,
  classOf,
  cssFamily,
  emptyGoogleFilter,
  folderName,
  googleClassLabels,
  googleSortLabels,
  googleFilterCount,
  hasItalic,
  loadPreview,
  parseStyle,
  sortGoogle,
  styleLabel,
  type GoogleSort,
} from "./google";
import {
  categoryOf,
  emptyFilter,
  filterCount as countFilters,
  arrangeGroups,
  matchesField,
  moveGroup,
  parseLayout,
  type FilterLayout,
  matchesSearch,
  searchFields,
  SEARCH_FIELDS,
  type SearchIn,
  searchText,
  parseQuery,
  passesFilter,
  sameRange,
  serializeQuery,
  SET_FILTERS,
  STYLES_PRESETS,
  STYLES_SCALE,
  SUBCLASSES,
  WEIGHT_PRESETS,
  WEIGHT_SCALE,
  WIDTH_PRESETS,
  WIDTH_SCALE,
  type Filter,
  type Query,
  type Range,
  type SetFilter,
} from "./filters";
import { outlineFile, outlineSvg, type GlyphOutline } from "./outline";
import { ALL_COLUMNS, COLUMNS, DEFAULT_COLUMNS, gridTemplate, moveColumn, parseColumns, tableMinWidth, type ColumnId } from "./columns";
import { closestFace, oneLine, designCSS, designLines, frameMode, frameModes, MAX_LINES, type FrameMode } from "./design";
import { hydrateIcons, icon } from "./icons";
import { codeOf, copyForms, iconMatches, labelOf, looksLikeIcons } from "./symbols";
import { dateLocale, LOCALES, N_, setLanguage, t, tn, translateStatic, type Language } from "./i18n";
import { timed } from "./perf";
import { isDeclared, loadWaiting, previewFamily } from "./previewfonts";
import { VirtualList } from "./virtual";
import { fileName, selectByRule, selectionImpact, versionNumber, type SelectRule } from "./insights";
import { matchesRule, parseRule, type Rule } from "./rules";
import { GLYPH_GROUPS, LANGUAGES, previewTexts, specimen } from "./samples";
import { editTag, TAG_COLORS, tagColor } from "./tags";

// ------------------------------------------------------------------ types & state

interface Family {
  key: string;
  name: string;
  /** Every face is a font installed in the OS folders (always active, read-only file). */
  system: boolean;
  /** Synchronised by Adobe Creative Cloud: read-only like a system font, in a section of its own. */
  adobe: boolean;
  /** At least one face is recorded in the library (favourite, tags, collections). */
  inLibrary: boolean;
  faces: Face[];
  rep: Face;
  paths: string[];
  starred: boolean;
  variable: boolean;
  classification: string;
  /** The finer class of the representative style, when it could be told. */
  subclass: string | null;
  /** The latest import among its styles. */
  addedAt: number;
  /** The most recent use of one of its styles on this computer, if any lately. */
  used: FontUsage | null;
  /** See `searchText`. */
  search: string;
  /** See `searchFields`. */
  fields: Record<(typeof SEARCH_FIELDS)[number], string>;
}

type Activation = "inactive" | "temporary" | "persistent" | "mixed" | "system" | "missing";
type Tab = "specimen" | "styles" | "glyphs" | "languages" | "features" | "axes" | "info";
type MenuSort = "name" | "name-desc" | "recent" | "used" | "styles";
/** What a column header can sort by, on top of the orders of the sort menu. */
type ColumnSort = "format" | "class" | "designer" | "foundry" | "version" | "glyphs";
type Sort = MenuSort | ColumnSort;
type Theme = "auto" | "light" | "dark";
type View = "grid" | "rows";

const classLabels = (): Record<string, string> => ({
  sans: t("Sans serif"),
  serif: t("Serif"),
  slab: t("Slab serif"),
  mono: t("Monospace"),
  script: t("Script"),
  display: t("Display"),
  symbol: t("Symbols & icons"),
  other: t("Other"),
});

const subclassLabels = (): Record<string, string> => ({
  didone: t("Didone"),
  transitional: t("Transitional"),
  oldstyle: t("Oldstyle"),
  geometric: t("Geometric"),
  humanist: t("Humanist"),
  "neo-grotesque": t("Neo-grotesque"),
  formal: t("Formal"),
  calligraphic: t("Calligraphic"),
  handwritten: t("Handwritten"),
  blackletter: t("Blackletter"),
  ornamental: t("Ornamental"),
  distressed: t("Distressed"),
});

const levelLabels = (): Record<string, string> => ({ low: t("Low"), regular: t("Regular"), high: t("High") });
const figureLabels = (): Record<string, string> => ({ lining: t("Lining"), oldstyle: t("Old-style"), tabular: t("Tabular") });
const slantLabels = (): Record<string, string> => ({ upright: t("Upright"), italic: t("Italic"), backslant: t("Backslant") });
const technologyLabels = (): Record<string, string> => ({ truetype: "TrueType", cff: "CFF", cff2: "CFF2" });
const formatLabels = (): Record<string, string> => ({ ttf: "TTF", otf: "OTF", ttc: "TTC", otc: "OTC" });
const scriptLabels = (): Record<string, string> => ({
  latin: t("Latin"),
  greek: t("Greek"),
  cyrillic: t("Cyrillic"),
  arabic: t("Arabic"),
  hebrew: t("Hebrew"),
  devanagari: t("Devanagari"),
  bengali: t("Bengali"),
  gujarati: t("Gujarati"),
  gurmukhi: t("Gurmukhi"),
  odia: t("Odia"),
  tamil: t("Tamil"),
  telugu: t("Telugu"),
  kannada: t("Kannada"),
  malayalam: t("Malayalam"),
  sinhala: t("Sinhala"),
  thai: t("Thai"),
  lao: t("Lao"),
  georgian: t("Georgian"),
  armenian: t("Armenian"),
  han: t("Han (Chinese)"),
  kana: t("Kana (Japanese)"),
  hangul: t("Hangul (Korean)"),
});

const sortLabels = (): Record<MenuSort, string> => ({
  name: t("Name (A → Z)"),
  "name-desc": t("Name (Z → A)"),
  recent: t("Date added (newest first)"),
  used: t("Last used (newest first)"),
  styles: t("Number of styles"),
});

const featureNames = (): Record<string, string> => ({
  liga: t("Standard ligatures"),
  dlig: t("Discretionary ligatures"),
  hlig: t("Historical ligatures"),
  calt: t("Contextual alternates"),
  kern: t("Kerning"),
  smcp: t("Small capitals"),
  c2sc: t("Capitals to small capitals"),
  pcap: t("Petite capitals"),
  case: t("Case-sensitive forms"),
  onum: t("Oldstyle figures"),
  lnum: t("Lining figures"),
  tnum: t("Tabular figures"),
  pnum: t("Proportional figures"),
  zero: t("Slashed zero"),
  frac: t("Fractions"),
  sups: t("Superscript"),
  subs: t("Subscript"),
  sinf: t("Scientific inferiors"),
  ordn: t("Ordinals"),
  swsh: t("Swashes"),
  salt: t("Stylistic alternates"),
  titl: t("Titling forms"),
  ccmp: t("Glyph composition"),
  locl: t("Localized forms"),
  mark: t("Mark positioning"),
  mkmk: t("Mark to mark positioning"),
});
const featureLabel = (tag: string): string =>
  featureNames()[tag] ??
  (/^ss\d\d$/.test(tag)
    ? t("Stylistic set {n}", { n: +tag.slice(2) })
    : /^cv\d\d$/.test(tag)
      ? t("Character variant {n}", { n: +tag.slice(2) })
      : tag);

/** Share of each OS/2 width class, in percent of the normal width. */
const WIDTH_PERCENT = [50, 62.5, 75, 87.5, 100, 112.5, 125, 150, 200];

const DEFAULT_ON = new Set(["liga", "calt", "kern", "ccmp", "locl", "mark", "mkmk", "clig", "rlig"]);

const state = {
  lib: null as Library | null,
  libraries: [] as LibraryInfo[],
  systemFaces: [] as Face[],
  systemPaths: new Set<string>(),
  systemLoading: true,
  families: [] as Family[],
  sidebar: "all",
  selected: null as string | null,
  /** Families ticked together with ⌘ or Shift (two or more, else empty): `selected` stays the one the details show. */
  picked: new Set<string>(),
  /** Where a Shift selection starts. */
  anchor: null as string | null,
  /** Collections, tags or smart sets ticked together in the sidebar (two or more, of one kind, else empty): `sidebar` is the last one. */
  navPicked: new Set<string>(),
  search: "",
  filter: emptyFilter(),
  showFilters: false,
  /** Every OpenType tag found, with the number of families offering it. */
  featureCounts: new Map<string, number>(),
  allFeatures: false,
  /** Families having each script, format, technology ("script:latin"…) or fine class ("sub:didone"). */
  traitCounts: new Map<string, number>(),
  allScripts: false,
  /** The filter groups as last drawn, in order: what dragging one moves it among. */
  filterIds: [] as string[],
  sort: "name" as Sort,
  /** The last use of each font (by PostScript name) within the last 30 days. */
  usage: new Map<string, FontUsage>(),
  expanded: new Set<string>(),
  previewText: "",
  previewSize: 28,
  tab: "specimen" as Tab,
  faceId: null as string | null,
  details: new Map<string, FaceDetails>(),
  languages: new Map<string, boolean[]>(),
  languageFilter: "all" as "all" | "yes" | "no",
  glyphGroup: "all",
  glyphSearch: "",
  features: new Map<string, boolean>(),
  axes: new Map<string, number>(),
  selectedChar: null as number | null,
  /** The big character is drawn as a glyph or as its outline. */
  glyphView: "glyph" as "glyph" | "outline",
  showPoints: true,
  /** The outlines read, by "file id:code"; `null` for a character the style cannot draw. */
  outlines: new Map<string, GlyphOutline | null>(),
  tileColor: "blue",
  google: null as GoogleCatalog | null,
  googleLoading: false,
  googleError: null as string | null,
  googleBusy: new Set<string>(),
  /** The Google families in the library, with whether Google changed them since. */
  googleInstalled: new Map<string, GoogleInstalled>(),
  googleSort: "popular" as GoogleSort,
  googleFilter: emptyGoogleFilter(),
  googleLimit: 120,
  googleQuery: "",
  insights: null as Insights | null,
  insightsError: null as string | null,
  insightsView: "overview" as InsightsView,
  /** Files ticked for the Trash. */
  insightsSelected: new Set<string>(),
  insightsLimit: 100,
  /** The comparison of styles that replaces the list while it is open. */
  compare: null as { items: { family: string; face: string }[]; mode: CompareMode } | null,
  /** "Preview in your design": the text selected in an application, shown in every family. */
  design: null as { client: string; selection: DesignSelection } | null,
};

const INSIGHTS_PAGE = 100;

type InsightsView = "overview" | "conflicts" | "duplicates" | "others" | "merge";

/** Where the user has been in the sidebar, for Back and Forward. `current` is what is shown now. */
interface Place {
  sidebar: string;
  navPicked: string[];
  insightsView: InsightsView;
  /** The family that was selected in it. */
  selected: string | null;
}
const HISTORY_MAX = 50;
const trail = { back: [] as Place[], forward: [] as Place[], current: null as Place | null, restoring: false };
const viewKey = (v: Place) => `${v.sidebar}|${v.navPicked.join(",")}|${v.insightsView}`;

/** "Recently used" goes back this far. */
const USAGE_DAYS = 30;

const GOOGLE_PAGE = 120;

const $ = <T extends HTMLElement = HTMLElement>(sel: string) => document.querySelector<T>(sel)!;

const esc = (value: unknown) => String(value ?? "").replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/** OpenType tags come from font files: keep them to safe characters before using them in CSS. */
const cssTag = (tag: string) => tag.replace(/[^A-Za-z0-9 _]/g, "");

const isSystemFace = (f: Face) => f.id.startsWith("sys-");
/** A font in the folder where Creative Cloud keeps the fonts it synchronises. */
const isAdobePath = (path: string) => /[\\/]coresync[\\/]plugins[\\/]livetype/i.test(path);

/** Settings an organisation imposes (read at start): they win over what is stored, and cannot be changed. */
let managed: Record<string, string> = {};

function stored(key: string, fallback: string): string {
  if (key in managed) return managed[key];
  try {
    return localStorage.getItem(key) ?? fallback;
  } catch {
    return fallback;
  }
}
function store(key: string, value: string) {
  if (key in managed) return;
  try {
    localStorage.setItem(key, value);
  } catch {
    /* storage unavailable: the choice lasts for this session only */
  }
}

/** The sizes of the preview, in points. */
const PREVIEW_MIN = 8;
const PREVIEW_MAX = 200;

const settings = {
  get copyOnImport() {
    return stored("copyOnImport", "true") !== "false";
  },
  set copyOnImport(v: boolean) {
    store("copyOnImport", String(v));
  },
  get folderCollections() {
    return stored("folderCollections", "false") === "true";
  },
  set folderCollections(v: boolean) {
    store("folderCollections", String(v));
  },
  get language(): Language {
    const v = stored("language", "auto");
    return LOCALES.some((l) => l.code === v) ? (v as Language) : "auto";
  },
  set language(v: Language) {
    store("language", v);
  },
  get theme(): Theme {
    const t = stored("theme", "dark");
    return t === "auto" || t === "light" ? t : "dark";
  },
  set theme(v: Theme) {
    store("theme", v);
  },
  /** The order of the filter groups and the ones pinned in view. */
  get listColumns(): ColumnId[] {
    return parseColumns(stored("listColumns", ""));
  },
  set listColumns(v: ColumnId[]) {
    store("listColumns", JSON.stringify(v));
  },
  get filterLayout(): FilterLayout {
    return parseLayout(stored("filterLayout", ""));
  },
  set filterLayout(v: FilterLayout) {
    store("filterLayout", JSON.stringify(v));
  },
  /** Where the search looks: "any" or one field of `SEARCH_FIELDS`. */
  get searchIn(): SearchIn {
    const v = stored("searchIn", "any");
    return (SEARCH_FIELDS as readonly string[]).includes(v) ? (v as SearchIn) : "any";
  },
  set searchIn(v: SearchIn) {
    store("searchIn", v);
  },
  get view(): View {
    return stored("view", "grid") === "rows" ? "rows" : "grid";
  },
  set view(v: View) {
    store("view", v);
  },
  get inspector() {
    return stored("inspector", "true") !== "false";
  },
  set inspector(v: boolean) {
    store("inspector", String(v));
  },
  get google() {
    return stored("google", "true") !== "false";
  },
  set google(v: boolean) {
    store("google", String(v));
  },
  get plugins() {
    return stored("plugins", "true") !== "false";
  },
  set plugins(v: boolean) {
    store("plugins", String(v));
  },
  get pluginsGoogle() {
    return stored("pluginsGoogle", "true") !== "false";
  },
  set pluginsGoogle(v: boolean) {
    store("pluginsGoogle", String(v));
  },
  /** A document that asks for one style gets its whole family turned on. */
  get pluginsAsk() {
    return stored("pluginsAsk", "false") === "true";
  },
  set pluginsAsk(v: boolean) {
    store("pluginsAsk", String(v));
  },
  /** The welcome guide was shown (or skipped), or the library already held fonts. */
  get onboarded() {
    return stored("onboarded", "false") === "true";
  },
  set onboarded(v: boolean) {
    store("onboarded", String(v));
  },
  /** The icon in the menu bar: closing the window keeps Typeshelf running. */
  get trayKeep() {
    return stored("trayKeep", "false") === "true";
  },
  set trayKeep(v: boolean) {
    store("trayKeep", String(v));
  },
  /** The key combination that brings Typeshelf forward from any application ("" when off). */
  get globalShortcut(): string {
    return stored("globalShortcut", "CommandOrControl+Alt+T");
  },
  set globalShortcut(v: string) {
    store("globalShortcut", v);
  },
  /** Applications Typeshelf scripts itself (macOS), by name. */
  get scriptedHosts(): string[] {
    try {
      const v = JSON.parse(stored("scriptedHosts", "[]"));
      return Array.isArray(v) ? v.filter((n): n is string => typeof n === "string") : [];
    } catch {
      return [];
    }
  },
  set scriptedHosts(v: string[]) {
    store("scriptedHosts", JSON.stringify(v));
  },
  get fontFormat(): "any" | "otf" | "ttf" {
    const v = stored("fontFormat", "any");
    return v === "otf" || v === "ttf" ? v : "any";
  },
  set fontFormat(v: "any" | "otf" | "ttf") {
    store("fontFormat", v);
  },
  get blockWebFonts() {
    return stored("blockWebFonts", "true") !== "false";
  },
  set blockWebFonts(v: boolean) {
    store("blockWebFonts", String(v));
  },
  get pluginsFamily() {
    return stored("pluginsFamily", "false") === "true";
  },
  set pluginsFamily(v: boolean) {
    store("pluginsFamily", String(v));
  },
  get previewText() {
    return stored("previewText", "");
  },
  set previewText(v: string) {
    store("previewText", v);
  },
  get previewSize(): number {
    const size = Math.round(Number(stored("previewSize", "28")));
    return size >= PREVIEW_MIN && size <= PREVIEW_MAX ? size : 28;
  },
  set previewSize(v: number) {
    store("previewSize", String(v));
  },
  get previewWrap() {
    return stored("previewWrap", "false") === "true";
  },
  set previewWrap(v: boolean) {
    store("previewWrap", String(v));
  },
  get updateCheck() {
    return stored("updateCheck", "true") !== "false";
  },
  set updateCheck(v: boolean) {
    store("updateCheck", String(v));
  },
  /** When the last check ran, in milliseconds since 1970. */
  get updateCheckedAt(): number {
    return Number(stored("updateCheckedAt", "0")) || 0;
  },
  set updateCheckedAt(v: number) {
    store("updateCheckedAt", String(v));
  },
  /** The version the user chose to skip with "Later". */
  get updateSkipped() {
    return stored("updateSkipped", "");
  },
  set updateSkipped(v: string) {
    store("updateSkipped", v);
  },
  get googleCjk() {
    return stored("googleCjk", "false") === "true";
  },
  set googleCjk(v: boolean) {
    store("googleCjk", String(v));
  },
};

const applyTheme = () => (document.documentElement.dataset.theme = settings.theme);

/** Sets the language of the interface and redraws what is already on screen. */
async function applyLanguage() {
  await setLanguage(settings.language);
  translateStatic();
  document.title = "Typeshelf";
}

// ------------------------------------------------------------------ fonts in the web view

/** The id the backend knows the font file of a face by. */
const fileId = (face: Face) => face.previewId ?? face.id;

/** Lazily declares an @font-face for a face and returns its CSS family name. */
const cssFont = (face: Face) => previewFamily(state.lib?.id ?? "", fileId(face));

// ------------------------------------------------------------------ icon fonts

/** Symbols shown before "Show more": a font can hold thousands. */
const ICON_PAGE = 360;

const iconView = {
  /** Family key → its symbols, being read, or why they could not be read. */
  glyphs: new Map<string, IconGlyph[] | "loading" | { error: string }>(),
  /** The family searched alone, or "" for all of them. */
  font: "",
  /** `family key|glyph id` of the symbol whose copies are offered. */
  selected: "",
  limit: ICON_PAGE,
  query: "",
  frame: 0,
};

const iconFamilies = () => state.families.filter((f) => matches(f, "icons")).sort((a, b) => byName.compare(a.name, b.name));

function loadIconGlyphs(fam: Family) {
  if (iconView.glyphs.has(fam.key)) return;
  iconView.glyphs.set(fam.key, "loading");
  api.iconGlyphs(fileId(cardFace(fam))).then(
    (list) => iconView.glyphs.set(fam.key, list),
    (e) => iconView.glyphs.set(fam.key, { error: String(e) }),
  ).finally(() => {
    // One redraw for the families that finish together.
    iconView.frame ||= requestAnimationFrame(() => {
      iconView.frame = 0;
      if (isIcons()) renderIcons();
    });
  });
}

/** What shows a symbol: its character, or the word of its ligature when no character draws it. */
const iconText = (g: IconGlyph) => (g.codepoint !== null ? String.fromCodePoint(g.codepoint) : (g.ligatures[0] ?? ""));

function renderIcons() {
  $("#filter-bar").hidden = true;
  previewObserver?.disconnect();
  const list = $("#family-list");
  list.classList.remove("rows");
  const families = iconFamilies();
  if (iconView.font && !families.some((f) => f.key === iconView.font)) iconView.font = "";
  const scope = iconView.font ? families.filter((f) => f.key === iconView.font) : families;
  scope.forEach(loadIconGlyphs);
  if (state.search !== iconView.query) {
    iconView.query = state.search;
    iconView.limit = ICON_PAGE;
  }
  const found: { fam: Family; g: IconGlyph }[] = [];
  let reading = 0;
  let failed = "";
  let total = 0;
  for (const fam of scope) {
    const got = iconView.glyphs.get(fam.key);
    if (Array.isArray(got)) {
      total += got.length;
      for (const g of got) if (iconMatches(g, state.search)) found.push({ fam, g });
    } else if (got && got !== "loading") failed = got.error;
    else reading++;
  }
  $("#list-title").textContent = t("Icon fonts");
  $("#list-subtitle").textContent = reading ? t("reading the symbols…") : tn(found.length, "{n} symbol", "{n} symbols");
  const picker = `<select id="icon-font" aria-label="${esc(t("Icon font"))}">
      <option value="">${esc(t("All icon fonts"))} (${families.length})</option>
      ${families.map((f) => `<option value="${esc(f.key)}"${f.key === iconView.font ? " selected" : ""}>${esc(f.name)}</option>`).join("")}
    </select>`;
  const chosen = found.find((c) => `${c.fam.key}|${c.g.glyphId}` === iconView.selected);
  const detail = chosen ? iconDetail(chosen.fam, chosen.g) : `<p class="icon-hint">${esc(t("Search by name, by the word of a ligature or by code (E001). Select a symbol to copy it."))}</p>`;
  const shown = found.slice(0, iconView.limit);
  const rest = found.length - shown.length;
  list.classList.toggle("is-empty", false);
  list.innerHTML = `<div class="icon-bar">${picker}${detail}</div>${
    shown.length
      ? shown
          .map(({ fam, g }) => {
            const key = `${fam.key}|${g.glyphId}`;
            const text = iconText(g);
            return `<button type="button" class="icon-cell${key === iconView.selected ? " selected" : ""}" data-icon="${esc(key)}" title="${esc(labelOf(g))}">
              <span class="icon-glyph" style="font-family:${previewFamily(state.lib?.id ?? "", fileId(cardFace(fam)))}">${esc(text)}</span>
              <span class="icon-label">${esc(labelOf(g))}</span></button>`;
          })
          .join("")
      : `<div class="icon-empty">${
          reading
            ? `<span class="spinner"></span> ${esc(t("Reading the symbols…"))}`
            : failed
              ? esc(failed)
              : esc(total ? t("No symbol matches the search.") : t("These fonts have no symbols to list."))
        }</div>`
  }${rest > 0 ? `<button class="more-button" data-action="icons-more">${esc(t("Show more ({n} left)", { n: rest }))}</button>` : ""}`;
}

function iconDetail(fam: Family, g: IconGlyph): string {
  const forms = copyForms(g);
  const names: Record<string, string> = { char: t("Character"), css: t("CSS code"), html: t("HTML entity"), ligature: t("Ligature word"), name: t("Name") };
  return `<div class="icon-detail">
    <span class="icon-big" style="font-family:${previewFamily(state.lib?.id ?? "", fileId(cardFace(fam)))}">${esc(iconText(g))}</span>
    <div class="icon-info"><strong>${esc(labelOf(g))}</strong><span>${esc(fam.name)}${g.codepoint !== null ? ` · ${esc(codeOf(g))}` : ""}</span>
      <div class="icon-copies">${forms.map((f) => `<button type="button" data-icon-copy="${f.key}" title="${esc(f.text)}">${esc(names[f.key])}</button>`).join("")}<button type="button" data-icon-copy="svg">SVG</button></div></div>
  </div>`;
}

function iconsChange(target: HTMLElement) {
  if (target.id !== "icon-font") return;
  iconView.font = (target as HTMLSelectElement).value;
  iconView.selected = "";
  iconView.limit = ICON_PAGE;
  renderIcons();
}

function iconsClick(target: HTMLElement) {
  if (target.closest('[data-action="icons-more"]')) {
    iconView.limit += ICON_PAGE;
    const scroll = $("#family-list").scrollTop;
    renderIcons();
    $("#family-list").scrollTop = scroll;
    return;
  }
  const cell = target.closest<HTMLElement>("[data-icon]");
  if (cell) {
    iconView.selected = iconView.selected === cell.dataset.icon ? "" : cell.dataset.icon!;
    const scroll = $("#family-list").scrollTop;
    renderIcons();
    $("#family-list").scrollTop = scroll;
    return;
  }
  const copy = target.closest<HTMLElement>("[data-icon-copy]")?.dataset.iconCopy;
  if (!copy) return;
  const [key, gid] = iconView.selected.split("|");
  const fam = familyByKey(key);
  const g = (iconView.glyphs.get(key) as IconGlyph[] | undefined)?.find((x) => String(x.glyphId) === gid);
  if (!fam || !g) return;
  const done = () => toast(t("Copied"));
  const failedCopy = () => toast(t("Copy failed"), true);
  if (copy === "svg") {
    api.glyphOutlineById(fileId(cardFace(fam)), g.glyphId).then((o) => navigator.clipboard.writeText(outlineFile(o)).then(done, failedCopy), (e) => toast(String(e), true));
    return;
  }
  const text = copyForms(g).find((f) => f.key === copy)?.text;
  if (text) navigator.clipboard.writeText(text).then(done, failedCopy);
}

// ------------------------------------------------------------------ derived data

const byName = new Intl.Collator(undefined, { sensitivity: "base", numeric: true });

// Derived from the families and the library: filled again by every rebuild.
const familiesByKey = new Map<string, Family>();
const activations = new Map<Family, Activation>();
const collectionMembers = new Map<string, Set<string>>();
const tagMembers = new Map<string, Set<string>>();
/** Sidebar key → number of families, counted when first shown. */
const counts = new Map<string, number>();

/** Collections and tags both nest: the same helpers serve the two ("col" or "tag"). */
type Kind = "col" | "tag";
const nodesOf = (kind: Kind): (Collection | Tag)[] => (kind === "col" ? state.lib?.collections : state.lib?.tags) ?? [];

/** What is directly inside `parent` (null: at the top, where what has lost its parent also lands). */
function childrenOf(parent: string | null, kind: Kind = "col"): (Collection | Tag)[] {
  const all = nodesOf(kind);
  const known = new Set(all.map((c) => c.id));
  return all.filter((c) => (parent === null ? !c.parent || !known.has(c.parent) : c.parent === parent));
}

/** An item and everything inside it. */
function within(id: string, kind: Kind = "col"): Set<string> {
  const found = new Set<string>();
  const walk = (at: string) => {
    if (found.has(at)) return;
    found.add(at);
    childrenOf(at, kind).forEach((c) => walk(c.id));
  };
  walk(id);
  return found;
}

/** The ancestors of an item, nearest first. */
function ancestorsOf(id: string, kind: Kind = "col"): string[] {
  const parentOf = (at: string) => nodesOf(kind).find((c) => c.id === at)?.parent;
  const out: string[] = [];
  for (let at = parentOf(id); at && !out.includes(at); at = parentOf(at)) out.push(at);
  return out;
}

/** The collections and tags opened in the sidebar (their ids never meet). */
const openCollections = new Set<string>(JSON.parse(stored("openCollections", "[]")) as string[]);
const saveOpenCollections = () => store("openCollections", JSON.stringify([...openCollections]));

function indexLookups() {
  familiesByKey.clear();
  for (const fam of state.families) familiesByKey.set(fam.key, fam);
  activations.clear();
  counts.clear();
  collectionMembers.clear();
  // A collection holds its own fonts and those of the collections inside it.
  const membership = state.lib?.membership ?? {};
  const members = (id: string, seen: Set<string>): string[] => {
    if (seen.has(id)) return [];
    seen.add(id);
    return [...(membership[id] ?? []), ...childrenOf(id).flatMap((c) => members(c.id, seen))];
  };
  for (const c of state.lib?.collections ?? []) collectionMembers.set(c.id, new Set(members(c.id, new Set())));
  tagMembers.clear();
  for (const [id, faces] of Object.entries(state.lib?.tagMembership ?? {})) tagMembers.set(id, new Set(faces));
}

function countOf(key: string): number {
  let count = counts.get(key);
  if (count === undefined) {
    count = 0;
    for (const fam of state.families) if (matches(fam, key)) count++;
    counts.set(key, count);
  }
  return count;
}

/** Library faces plus installed fonts not yet recorded in the library, grouped by family. */
/** What the search looks into: the faces of a family, then its note. */
function familySearch(name: string, faces: Face[]): string {
  const note = state.lib?.notes[name];
  return note ? `${searchText(faces)}\n${note.toLowerCase()}` : searchText(faces);
}

function rebuild() {
  timed("rebuild", indexFamilies);
}

function indexFamilies() {
  // A library file that is not on this computer shows the installed copy of the same font.
  const installed = new Map(state.systemFaces.map((f) => [f.psName, f]));
  const lib = (state.lib?.faces ?? []).map((f) => {
    const copy = f.available ? undefined : installed.get(f.psName);
    return copy ? { ...f, path: copy.path, available: true, previewId: copy.id } : f;
  });
  const known = new Set(lib.map((f) => f.psName));
  const faces = [...lib, ...state.systemFaces.filter((f) => !known.has(f.psName))];
  const groups = new Map<string, Face[]>();
  for (const face of faces) {
    const list = groups.get(face.family) ?? [];
    list.push(face);
    groups.set(face.family, list);
  }
  const score = (f: Face) =>
    Math.abs(f.weight - 400) + (f.italic ? 500 : 0) - (/^(regular|roman|book|normal)$/i.test(f.style) ? 1 : 0);
  state.families = [...groups.entries()]
    .map(([name, faces]) => {
      faces.sort((a, b) => a.weight - b.weight || Number(a.italic) - Number(b.italic));
      const rep = faces.reduce((best, f) => (score(f) < score(best) ? f : best));
      return {
        key: name,
        name,
        system: faces.every((f) => state.systemPaths.has(f.path)),
        adobe: faces.every((f) => isAdobePath(f.path)),
        inLibrary: faces.some((f) => !isSystemFace(f)),
        faces,
        rep,
        paths: [...new Set(faces.filter((f) => f.available).map((f) => f.path))],
        starred: faces.some((f) => f.starred),
        variable: faces.some((f) => f.variable),
        classification: categoryOf(rep),
        subclass: rep.traits?.subclass ?? null,
        addedAt: faces.reduce((latest, f) => Math.max(latest, f.addedAt), 0),
        used: faces.reduce<FontUsage | null>((latest, f) => {
          const use = state.usage.get(f.psName);
          return use && (!latest || use.at > latest.at) ? use : latest;
        }, null),
        search: familySearch(name, faces),
        fields: searchFields(faces, state.lib?.notes[name]),
      };
    })
    .sort((a, b) => byName.compare(a.name, b.name));
  indexLookups();
  state.featureCounts = new Map();
  for (const fam of state.families) {
    for (const tag of new Set(fam.faces.flatMap((f) => f.features))) {
      state.featureCounts.set(tag, (state.featureCounts.get(tag) ?? 0) + 1);
    }
  }
  state.traitCounts = new Map();
  for (const fam of state.families) {
    const seen = new Set<string>();
    for (const face of fam.faces) {
      const measured = face.traits;
      if (!measured) continue;
      measured.scripts.forEach((script) => seen.add(`script:${script}`));
      seen.add(`format:${measured.format}`);
      seen.add(`tech:${measured.technology}`);
    }
    if (fam.subclass) seen.add(`sub:${fam.subclass}`);
    for (const key of seen) state.traitCounts.set(key, (state.traitCounts.get(key) ?? 0) + 1);
  }
  if (state.selected && !state.selected.startsWith("g:") && !familyByKey(state.selected)) state.selected = null;
  prunePicked(familiesByKey.keys());
}

function activation(family: Family): Activation {
  let act = activations.get(family);
  if (!act) activations.set(family, (act = activationOf(family)));
  return act;
}

function activationOf(family: Family): Activation {
  if (!family.paths.length) return "missing";
  const own = family.faces.filter((f) => f.available && !state.systemPaths.has(f.path));
  if (!own.length) return "system";
  const scopes = own.map(scopeOfFace);
  if (scopes.every((s) => s === "none")) return "inactive";
  if (scopes.every((s) => s === "temporary")) return "temporary";
  if (scopes.every((s) => s === "persistent")) return "persistent";
  return "mixed";
}

/** The scope of a file's style: the file's, or that of the style alone (collections), or of the other version turned on in its place. */
function scopeOfCopy(path: string, faceIndex: number): Scope | undefined {
  const active = state.lib?.activation ?? {};
  return active[path] ?? active[`${path}#${faceIndex}`];
}

function scopeOfFace(face: Face): Scope {
  return scopeOfCopy(face.path, face.faceIndex) ?? (face.versions ?? []).map((v) => scopeOfCopy(v.path, v.faceIndex)).find(Boolean) ?? "none";
}

const activationLabels = (): Record<Activation, string> => ({
  inactive: t("Not active"),
  temporary: t("Active until Typeshelf quits"),
  persistent: t("Active (permanent)"),
  mixed: t("Partially active"),
  system: t("Always active (installed on the system)"),
  missing: t("Not available on this computer"),
});

/** What to say about a family whose files are all elsewhere. */
function missingLabel(fam: Family): string {
  const device = fam.faces.find((f) => f.importedOn)?.importedOn;
  return device ? `${activationLabels().missing} · ${t("Imported on {device}", { device })}` : activationLabels().missing;
}

/** A document turned one of its styles on by itself, and it is still on. */
function isAutoActivated(family: Family): boolean {
  const auto = new Set(state.lib?.autoActivated ?? []);
  return auto.size > 0 && family.faces.some((f) => auto.has(f.path) || auto.has(`${f.path}#${f.faceIndex}`));
}

const isActive = (f: Family) => !["inactive", "missing"].includes(activation(f));

function matches(family: Family, key: string): boolean {
  switch (key) {
    case "all":
      return true;
    case "system":
      return family.system && !family.adobe;
    case "adobe":
      return family.adobe;
    case "icons":
      return looksLikeIcons(family.name, family.classification);
    case "library":
      return family.inLibrary && !family.system;
    case "active":
      return isActive(family);
    case "temporary":
      return activation(family) === "temporary";
    case "auto":
      return isAutoActivated(family);
    case "inactive":
      return activation(family) === "inactive";
    case "starred":
      return family.starred;
    case "recent":
      return !family.system && family.addedAt > Date.now() / 1000 - 30 * 86400;
    case "used":
      return family.used !== null;
  }
  if (key.startsWith("class:")) return family.classification === key.slice(6);
  if (key.startsWith("sub:")) return family.subclass === key.slice(4);
  if (key.startsWith("col:")) {
    const members = collectionMembers.get(key.slice(4));
    return !!members && family.faces.some((f) => members.has(f.id));
  }
  if (key.startsWith("tag:")) return inTag(family, key.slice(4));
  if (key.startsWith("set:")) return inSmartSet(family, key.slice(4));
  return true;
}

const queryCache = new Map<string, Query | null>();
const queryOf = (set: SmartSet) => {
  if (!queryCache.has(set.query)) queryCache.set(set.query, parseQuery(set.query));
  return queryCache.get(set.query)!;
};
/** Whether the search text is found where the search looks: every field, or the one chosen. */
const matchesSearchIn = (fam: Family, search: string, field: SearchIn) =>
  field === "any" ? matchesSearch(fam.search, search) : matchesField(fam.fields, search, field);
const smartSet = (id: string) => state.lib?.smartSets.find((s) => s.id === id);

/** Smart sets are evaluated live; a query never points at another set (see parseQuery). */
function inSmartSet(family: Family, id: string): boolean {
  const set = smartSet(id);
  const query = set && queryOf(set);
  return !!query && matches(family, query.scope) && passes(family, query.filter) && matchesSearchIn(family, query.search, query.field);
}

const facts = (family: Family) => ({ faces: family.faces, starred: family.starred, active: isActive(family) });

const ruleCache = new Map<string, Rule | null>();
const ruleOf = (json: string) => {
  if (!ruleCache.has(json)) ruleCache.set(json, parseRule(json));
  return ruleCache.get(json)!;
};

/** Manual tags check stored members; smart tags evaluate their rule (on system fonts too). */
function hasTag(family: Family, id: string): boolean {
  const tag = state.lib?.tags.find((t) => t.id === id);
  if (!tag) return false;
  if (tag.rule !== null) {
    const rule = ruleOf(tag.rule);
    return !!rule && matchesRule(rule, facts(family));
  }
  const members = tagMembers.get(id);
  return !!members && family.faces.some((f) => members.has(f.id));
}

const tagsOf = (family: Family) => (state.lib?.tags ?? []).filter((t) => hasTag(family, t.id));
const countRule = (rule: Rule) => state.families.filter((f) => matchesRule(rule, facts(f))).length;

const isGoogle = () => state.sidebar === "google";

const filterCount = (): number => (isGoogle() ? googleFilterCount(state.googleFilter) : countFilters(state.filter));

const passes = (fam: Family, filter: Filter) =>
  passesFilter(filter, fam, (status) => matches(fam, status), (id) => hasTag(fam, id));

/** In what the sidebar shows: with several items ticked, in any of them. */
const inSidebar = (fam: Family) =>
  state.navPicked.size > 1 ? [...state.navPicked].some((key) => matches(fam, key)) : matches(fam, state.sidebar);

const columnTexts: Partial<Record<Sort, (fam: Family) => string>> = {
  format: (fam) => formatOf(fam.rep.path),
  class: (fam) => classLabels()[fam.classification] ?? "",
  designer: (fam) => fam.rep.designer ?? "",
  foundry: (fam) => fam.rep.manufacturer ?? "",
  version: (fam) => fam.rep.version ?? "",
};

function visibleFamilies(): Family[] {
  const list = state.families.filter(
    (fam) => inSidebar(fam) && passes(fam, state.filter) && matchesSearchIn(fam, state.search, settings.searchIn),
  );
  // The families are already in name order.
  if (state.sort === "name-desc") list.reverse();
  else if (state.sort === "recent") list.sort((a, b) => b.addedAt - a.addedAt);
  // What was used lately comes in the order it was used, unless another order is asked for.
  else if (state.sort === "used" || (state.sort === "name" && state.sidebar === "used" && state.navPicked.size < 2)) {
    list.sort((a, b) => (b.used?.at ?? 0) - (a.used?.at ?? 0));
  } else if (state.sort === "styles") list.sort((a, b) => b.faces.length - a.faces.length);
  else if (state.sort === "glyphs") list.sort((a, b) => b.rep.glyphCount - a.rep.glyphCount);
  else if (columnTexts[state.sort]) {
    // Text columns: A → Z, what is empty last.
    const text = columnTexts[state.sort]!;
    list.sort((a, b) => {
      const [x, y] = [text(a), text(b)];
      return x === y ? 0 : !x ? 1 : !y ? -1 : byName.compare(x, y);
    });
  }
  return list;
}

const familyByKey = (key: string | null) => (key === null ? null : (familiesByKey.get(key) ?? null));
const familiesInCollection = (id: string) => state.families.filter((f) => matches(f, `col:${id}`));
/** A tag also holds what is tagged with the tags inside it; its chip, on a card, only shows what is set on the family. */
const inTag = (family: Family, id: string) => [...within(id, "tag")].some((tag) => hasTag(family, tag));
const familiesWithTag = (id: string) => state.families.filter((f) => inTag(f, id));
const familiesInSet = (id: string) => state.families.filter((f) => inSmartSet(f, id));

// ------------------------------------------------------------------ Google Fonts data

/** Catalogue families offered in the app (CJK ones only on request: they are very large). */
const googleBase = () => (state.google?.families ?? []).filter((f) => settings.googleCjk || !f.cjk);
const googleByName = (name: string) => state.google?.families.find((f) => f.family === name) ?? null;

/** Lower-cased names of families already present: library, installed, or downloaded from Google. */
function installedNames(): Set<string> {
  const names = new Set(state.families.map((f) => f.name.toLowerCase()));
  for (const face of state.lib?.faces ?? []) {
    const m = face.path.match(/[\\/]Google Fonts[\\/]([^\\/]+)[\\/][^\\/]+$/);
    if (m) names.add(m[1].toLowerCase());
  }
  return names;
}
const isInstalled = (f: GoogleFamily, names = installedNames()) =>
  names.has(f.family.toLowerCase()) || names.has(folderName(f.family).toLowerCase());

/** Library family matching a Google family, by name or by download folder. */
function libraryFamilyFor(name: string): Family | null {
  const folder = folderName(name);
  return (
    state.families.find((f) => f.name.toLowerCase() === name.toLowerCase()) ??
    state.families.find((f) => f.paths.some((p) => p.includes(`Google Fonts/${folder}/`) || p.includes(`Google Fonts\\${folder}\\`))) ??
    null
  );
}

function visibleGoogle(): GoogleFamily[] {
  const q = state.search.trim().toLowerCase();
  const f = state.googleFilter;
  const installed = installedNames();
  const list = googleBase().filter(
    (g) =>
      (!f.classes.size || f.classes.has(classOf(g))) &&
      (!f.variable || g.axes.length > 0) &&
      (!f.italic || hasItalic(g)) &&
      (!f.hideInstalled || !isInstalled(g, installed)) &&
      (!q || g.family.toLowerCase().includes(q) || g.designers.some((d) => d.toLowerCase().includes(q))),
  );
  return sortGoogle(list, state.googleSort);
}

async function loadGoogle(refresh = false) {
  if (state.googleLoading) return;
  state.googleLoading = true;
  state.googleError = null;
  syncGoogleStatus();
  if (isGoogle()) render();
  try {
    state.google = await api.googleCatalog(refresh);
    void loadGoogleInstalled();
    if (refresh) toast(tn(state.google.families.length, "Google Fonts catalog up to date: {n} family", "Google Fonts catalog up to date: {n} families"));
  } catch (e) {
    state.googleError = String(e);
    if (refresh || !isGoogle()) toast(String(e), true);
  } finally {
    state.googleLoading = false;
    syncGoogleStatus();
    render();
  }
}

async function loadGoogleInstalled() {
  try {
    state.googleInstalled = new Map((await api.googleInstalled()).map((g) => [g.family, g]));
  } catch {
    // Without the list, no update is offered.
    state.googleInstalled = new Map();
  }
  syncGoogleStatus();
  if (isGoogle()) render();
}

const googleUpdates = () => [...state.googleInstalled.values()].filter((g) => g.updateAvailable);

// ------------------------------------------------------------------ plugins (Photoshop, Illustrator…)

function showPluginStatus(status: PluginApiStatus | null) {
  const el = document.querySelector("#plugins-status");
  if (!el) return;
  el.textContent = !status
    ? t("Unknown status.")
    : !status.enabled
      ? t("Connection off: plugins cannot activate anything.")
      : status.listening
        ? t("Listening on 127.0.0.1:{port}.", { port: status.port })
        : (status.error ?? t("Starting…"));
}

/** Hands the font format preference and the web-font block to the backend. */
function configureFonts() {
  api.fontPreferences(settings.fontFormat, settings.blockWebFonts).catch(() => {});
}

/** The scripted applications (Pages, Word…): the ones turned on are handed to the backend. */
async function configureHosts() {
  const block = document.querySelector<HTMLElement>("#host-block");
  const list = document.querySelector<HTMLElement>("#host-list");
  if (!block || !list) return;
  let hosts: HostState[] = [];
  try {
    hosts = await api.hostsConfig(settings.scriptedHosts);
  } catch {
    /* not available here */
  }
  block.hidden = !hosts.length;
  list.innerHTML = hosts
    .map(
      (h) => `<label class="plugin-item check">
        ${pluginBadge(h.name.toLowerCase().replace(/ /g, "-"))}
        <span class="plugin-text"><strong>${esc(h.name)}</strong>${h.running ? `<span class="hint">${esc(t("Running"))}</span>` : ""}</span>
        <input type="checkbox" data-host="${esc(h.name)}" ${h.enabled ? "checked" : ""} />
      </label>`,
    )
    .join("");
}

async function configurePlugins() {
  try {
    showPluginStatus(await api.pluginApiConfig(settings.plugins, settings.pluginsGoogle, settings.pluginsFamily, settings.pluginsAsk));
  } catch {
    showPluginStatus(null);
  }
}

/** Where each plugin appears in its application. */
const pluginMenus: Record<string, string> = {
  photoshop: N_("Plugins ▸ Typeshelf"),
  illustrator: N_("Window ▸ Extensions ▸ Typeshelf"),
  "after-effects": N_("Window ▸ Extensions ▸ Typeshelf"),
  indesign: N_("Window ▸ Extensions ▸ Typeshelf"),
  sketch: N_("Plugins ▸ Typeshelf"),
  figma: N_("Plugins ▸ Development ▸ Typeshelf"),
};

/** A small badge in each host app's colours (Adobe-style monograms, the Sketch gem). */
function pluginBadge(id: string): string {
  const mono: Record<string, [string, string, string]> = {
    photoshop: ["Ps", "#001e36", "#31a8ff"],
    pages: ["Pg", "#3a2300", "#ff9f0a"],
    keynote: ["Kn", "#001a3a", "#0a84ff"],
    numbers: ["Nu", "#00260f", "#30d158"],
    "pixelmator-pro": ["Px", "#2a0030", "#ff5ac8"],
    word: ["W", "#0b2a5b", "#6ea8ff"],
    powerpoint: ["P", "#4a1608", "#ff7a4d"],
    excel: ["X", "#06331c", "#3ddc84"],
    illustrator: ["Ai", "#330000", "#ff9a00"],
    "after-effects": ["Ae", "#00005b", "#9999ff"],
    indesign: ["Id", "#49021f", "#ff3366"],
    incopy: ["Ic", "#2b0a35", "#e07bff"],
    "premiere-pro": ["Pr", "#00005b", "#9999ff"],
  };
  const m = mono[id];
  if (m) return `<span class="plugin-badge" style="background:${m[1]};color:${m[2]};border-color:${m[2]}" aria-hidden="true">${m[0]}</span>`;
  if (id === "figma")
    return `<span class="plugin-badge figma" aria-hidden="true"><svg viewBox="2 -2 20 28" width="16" height="22"><path d="M8 24a4 4 0 0 0 4-4v-4H8a4 4 0 0 0 0 8z" fill="#0acf83"/><path d="M4 12a4 4 0 0 1 4-4h4v8H8a4 4 0 0 1-4-4z" fill="#a259ff"/><path d="M4 4a4 4 0 0 1 4-4h4v8H8a4 4 0 0 1-4-4z" fill="#f24e1e"/><path d="M12 0h4a4 4 0 0 1 0 8h-4z" fill="#ff7262"/><path d="M20 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0z" fill="#1abcfe"/></svg></span>`;
  if (id === "sketch")
    return `<span class="plugin-badge sketch" aria-hidden="true"><svg viewBox="0 0 24 24" width="22" height="22"><path d="M7 3h10l5 6-10 12L2 9z" fill="#fdad00"/><path d="M12 21 7 9h10z" fill="#ea6c00"/><path d="M7 3 2 9h5zM17 3l5 6h-5z" fill="#fdd231"/><path d="M7 3h10l-2 6H9z" fill="#fdad00"/></svg></span>`;
  return "";
}

/** The fields of the settings an organisation imposes: shown as they are, and locked. */
const MANAGED_FIELDS: Record<string, string> = {
  updateCheck: "#setting-updates",
  google: "#setting-google",
  googleCjk: "#setting-google-cjk",
  plugins: "#setting-plugins",
  pluginsGoogle: "#setting-plugins-google",
  pluginsFamily: "#setting-plugins-family",
  pluginsAsk: "#setting-plugins-ask",
  copyOnImport: "#setting-copy",
  folderCollections: "#setting-folders",
  blockWebFonts: "#setting-block-web",
  fontFormat: "#setting-font-format",
  language: "#setting-language",
  trayKeep: "#setting-tray",
};

function markManaged() {
  const any = Object.keys(managed).length > 0;
  $("#managed-note").hidden = !any;
  for (const [key, selector] of Object.entries(MANAGED_FIELDS)) {
    if (!(key in managed)) continue;
    const field = document.querySelector<HTMLInputElement | HTMLSelectElement>(selector);
    if (!field) continue;
    field.disabled = true;
    field.title = t("Managed by your organization");
  }
}

async function renderPluginList() {
  const list = document.querySelector<HTMLElement>("#plugin-list");
  if (!list) return;
  let plugins: PluginInstallState[];
  try {
    plugins = await api.pluginsList();
  } catch (e) {
    list.innerHTML = `<p class="hint">${esc(String(e))}</p>`;
    return;
  }
  $("#plugin-cep-hint").hidden = !plugins.some((p) => p.id === "illustrator" || p.id === "after-effects");
  if (!plugins.length) {
    list.innerHTML = `<p class="hint">${esc(t("The plugins are for macOS, Windows and Linux."))}</p>`;
    return;
  }
  list.innerHTML = plugins
    .map((p) => {
      const status =
        p.state === "installed" ? t("Installed") : p.state === "outdated" ? t("Update available") : t("Not installed");
      const details = [t(pluginMenus[p.id] ?? "")];
      if (!p.appFound && p.state === "absent") details.push(t("{name} not found on this computer", { name: p.name }));
      const install = p.state === "installed" ? "" : `<button type="button" data-plugin-install="${p.id}"${managed.pluginInstall === "false" ? ` disabled title="${esc(t("Managed by your organization"))}"` : ""}>${esc(p.state === "outdated" ? t("Install update") : t("Install"))}</button>`;
      const remove = p.state === "absent" ? "" : `<button type="button" data-plugin-remove="${p.id}">${esc(t("Remove"))}</button>`;
      return `<div class="plugin-item">
        ${pluginBadge(p.id)}
        <div class="plugin-text"><strong>${esc(p.name)}</strong><span class="hint"><span class="plugin-state ${p.state}">${esc(status)}</span> · ${esc(details.join(" · "))}</span></div>
        <div class="plugin-actions">${install}${remove}</div>
      </div>`;
    })
    .join("");
}

/** Settings is a modal dialog, above the toasts: plugin results are shown under the list. */
function pluginMessage(text: string, error = false) {
  const el = $("#plugin-message");
  el.textContent = text;
  el.classList.toggle("error", error);
  el.hidden = !text;
}

async function installPlugin(id: string, button: HTMLButtonElement) {
  button.disabled = true;
  try {
    const outcome = await api.pluginInstall(id);
    const { name } = outcome.plugin;
    const parts = [t("{name} plugin installed.", { name })];
    if (id === "figma") {
      // Figma has no folder to drop a plugin into: it is imported once from the manifest.
      parts.push(t("In Figma, choose Plugins ▸ Development ▸ Import plugin from manifest…, then select manifest.json in {path}.", { path: outcome.path }));
      const sep = outcome.path.includes("\\") ? "\\" : "/";
      revealItemInDir(`${outcome.path}${sep}manifest.json`).catch(() => {});
    } else {
      parts.push(
        outcome.restart
          ? t("Restart {name} to load it.", { name })
          : t("Open {name}, then {menu}.", { name, menu: t(pluginMenus[id] ?? "") }),
      );
    }
    if (outcome.debugMode) parts.push(t("Adobe's debug mode for unsigned extensions is now on."));
    pluginMessage(parts.join(" "));
  } catch (e) {
    pluginMessage(String(e), true);
  }
  renderPluginList();
}

async function removePlugin(id: string, button: HTMLButtonElement) {
  button.disabled = true;
  try {
    const plugin = await api.pluginUninstall(id);
    pluginMessage(
      plugin.appRunning
        ? t("{name} plugin removed. Restart {name} to unload it.", { name: plugin.name })
        : t("{name} plugin removed.", { name: plugin.name }),
    );
  } catch (e) {
    pluginMessage(String(e), true);
  }
  renderPluginList();
}

/** The fonts of the documents the plugins reported lately, most recent first. */
let documentReports: DocumentReport[] = [];
/** The document whose card is shown. */
let shownDocument: { client: string; document: string | null } | null = null;

/** An activation asked from the card is under way. */
let documentBusy = false;

const reportKey = (r: { client: string; document: string | null }) => `${r.client}\n${r.document ?? ""}`;
const reportTitle = (r: DocumentReport) => (r.document ? `${r.client} · ${r.document}` : r.client);
const shortVersion = (version: string | null) => version?.match(/\d+(\.\d+)*/)?.[0] ?? "";

/** A plugin reported or activated the fonts of a document. */
function onDocumentChange({ report, open, activated }: DocumentChange) {
  documentReports = [report, ...documentReports.filter((r) => reportKey(r) !== reportKey(report))];
  const dialog = $<HTMLDialogElement>("#document-dialog");
  if (dialog.open && shownDocument && reportKey(shownDocument) === reportKey(report)) renderDocumentCard(report);
  else if (open && !dialog.open) {
    // Not over a window the user is busy with.
    if (document.querySelector("dialog[open]")) toast(t("Fonts to check: {document}", { document: reportTitle(report) }), false, 6000);
    else showDocumentCard(report);
  }
  if (activated) reload();
  else if (isInsights()) renderList();
}

function showDocumentCard(report: DocumentReport) {
  hideMenu();
  renderDocumentCard(report);
  $<HTMLDialogElement>("#document-dialog").showModal();
}

const documentGroups = (): [string, DocumentFont["state"][]][] => [
  [t("Missing"), ["missing", "error"]],
  [t("Other version"), ["otherVersion"]],
  [t("Not activated"), ["inactive"]],
  [t("Activated by Typeshelf"), ["activated"]],
  [t("Already available"), ["available"]],
];

function documentSummary(report: DocumentReport): string {
  const count = (...states: DocumentFont["state"][]) => report.fonts.filter((f) => states.includes(f.state)).length;
  const parts = [tn(report.fonts.length, "{n} font", "{n} fonts")];
  const activated = count("activated");
  if (activated) parts.push(tn(activated, "{n} activated", "{n} activated (several)"));
  const missing = count("missing", "error");
  if (missing) parts.push(tn(missing, "{n} missing", "{n} missing (several)"));
  const inactive = count("inactive");
  if (inactive) parts.push(tn(inactive, "{n} not activated", "{n} not activated (several)"));
  const other = count("otherVersion");
  if (other) parts.push(tn(other, "{n} of another version", "{n} of another version (several)"));
  return parts.join(" · ");
}

/** The backend words these in English: the web-font block is translated here. */
const BLOCKED_REASON = "comes from a web cache or browser folder: web fonts are blocked (Settings › Library)";
function localizeBlocked(message: string): string {
  return message.includes(BLOCKED_REASON) ? message.replace(BLOCKED_REASON, t(BLOCKED_REASON)) : message;
}

function documentFontDetail(font: DocumentFont): string {
  if (font.state === "otherVersion") {
    return t("The document uses version {wanted}, this computer has {found}", {
      wanted: shortVersion(font.wantedVersion),
      found: shortVersion(font.version),
    });
  }
  if (font.state === "error") return localizeBlocked(font.message ?? "");
  const parts = [];
  if (font.state === "activated") parts.push(font.source === "google" ? "Google Fonts" : t("From the library"));
  if (font.replaced) parts.push(t("replaces version {version}", { version: shortVersion(font.replaced) }));
  return parts.join(", ");
}

/** What a font of the card can be asked to do, if anything. */
function documentAction(font: DocumentFont): string | null {
  switch (font.state) {
    case "inactive":
      return t("Activate");
    case "otherVersion":
      return font.inLibrary && font.wantedVersion ? t("Activate version {version}", { version: shortVersion(font.wantedVersion) }) : null;
    case "missing":
      return settings.pluginsGoogle ? t("Try Google Fonts") : null;
    default:
      return null;
  }
}

const toActivate = (report: DocumentReport) => report.fonts.filter((f) => documentAction(f) !== null);
const missingNames = (report: DocumentReport) => report.fonts.filter((f) => f.state === "missing" || f.state === "error").map((f) => f.name);

/** Turns on fonts of the card shown; the card follows the report the backend sends back. */
async function activateDocumentFonts(names: string[]) {
  const shown = shownDocument;
  if (!shown || documentBusy) return;
  documentBusy = true;
  const current = () => documentReports.find((r) => reportKey(r) === reportKey(shown));
  const redraw = () => {
    const report = current();
    if (report) renderDocumentCard(report);
  };
  redraw();
  try {
    await api.documentActivate(shown.client, shown.document, names, settings.pluginsGoogle);
  } catch (e) {
    toast(String(e), true);
  } finally {
    documentBusy = false;
    // The event normally brought the new state; asking again does not depend on it.
    documentReports = await api.documentReports().catch(() => documentReports);
    redraw();
  }
}

function renderDocumentCard(report: DocumentReport) {
  shownDocument = { client: report.client, document: report.document };
  const badge = pluginBadge(report.client.toLowerCase().replace(/ /g, "-"));
  $("#document-head").innerHTML = `${badge}<div><h2>${esc(report.document ?? report.client)}</h2>
    <p class="muted small">${esc(report.document ? `${report.client} · ` : "")}${esc(documentSummary(report))}</p></div>`;
  const row = (font: DocumentFont) => {
    const version = shortVersion(font.version);
    const detail = documentFontDetail(font);
    const family = font.family && libraryFamilyFor(font.family) ? font.family : null;
    const action = documentAction(font);
    return `<li class="${font.state}">
      <span class="document-name"><span class="mono">${esc(font.name)}</span>${detail ? `<span class="muted small">${esc(detail)}</span>` : ""}</span>
      <span class="muted small mono">${version ? `v${esc(version)}` : ""}</span>
      ${action ? `<button type="button" class="link" data-activate="${esc(font.name)}"${documentBusy ? " disabled" : ""}>${esc(action)}</button>` : ""}
      ${family ? `<button type="button" class="link" data-family="${esc(family)}">${t("Show in library")}</button>` : ""}
    </li>`;
  };
  const all = $<HTMLButtonElement>("#document-activate-all");
  const todo = toActivate(report);
  all.hidden = todo.length < 2;
  all.disabled = documentBusy;
  all.textContent = documentBusy ? t("Activating…") : t("Activate all");
  $("#document-copy-missing").hidden = !missingNames(report).length;
  const list = $("#document-fonts");
  // Kept open across updates of the card.
  const unfolded = !!list.querySelector("details[open]");
  list.innerHTML = documentGroups()
    .map(([title, states]) => {
      const fonts = report.fonts.filter((f) => states.includes(f.state));
      if (!fonts.length) return "";
      const heading = `${esc(title)} <span class="muted">${fonts.length}</span>`;
      const rows = `<ul>${fonts.map(row).join("")}</ul>`;
      return states.includes("available")
        ? `<details${unfolded || fonts.length === report.fonts.length ? " open" : ""}><summary>${heading}</summary>${rows}</details>`
        : `<section><h3>${heading}</h3>${rows}</section>`;
    })
    .join("");
}

/** The disk space of the families downloaded from Google, for the settings. */
function googleSpace(): string {
  const all = [...state.googleInstalled.values()];
  if (!all.length) return "";
  const updates = googleUpdates().length;
  return ` · ${tn(all.length, "{n} downloaded family", "{n} downloaded families")}, ${sizeOf(all.reduce((sum, g) => sum + g.bytes, 0))}${updates ? ` · ${tn(updates, "{n} update", "{n} updates")}` : ""}`;
}

function syncGoogleStatus() {
  const el = document.querySelector("#google-status");
  if (!el) return;
  el.textContent = state.googleLoading
    ? t("Updating…")
    : state.google
      ? t("{count} · catalog of {date}", { count: tn(state.google.families.length, "{n} family", "{n} families"), date: dateOf(state.google.fetchedAt) }) + googleSpace()
      : (state.googleError ?? t("The catalog loads the first time you open the section."));
}

/** Downloads every style of a Google family into the library, optionally activating it. */
async function googleInstall(name: string, activate: boolean) {
  if (state.googleBusy.has(name) || !canEdit()) return;
  state.googleBusy.add(name);
  render();
  toast(t("Downloading {name}…", { name }), false, 120_000);
  try {
    const { paths, summary } = await api.googleDownload(name);
    if (summary.blocked.length) toast(tn(summary.blocked.length, "{n} web font blocked", "{n} web fonts blocked"), true);
    const errors = activate && paths.length ? await api.setActivation(paths, "persistent") : [];
    if (errors.length) toast(errors.join("\n"), true);
    else if (activate) toast(tn(paths.length, "{name}: {n} style installed and active", "{name}: {n} styles installed and active", { name }));
    else toast(tn(paths.length, "{name}: {n} style downloaded", "{name}: {n} styles downloaded", { name }));
  } catch (e) {
    toast(String(e), true);
  } finally {
    state.googleBusy.delete(name);
    await reload();
  }
}

/** Downloads a family again: its styles keep their place in the library, and what was on stays on. */
async function googleUpdate(name: string) {
  if (state.googleBusy.has(name) || !canEdit()) return false;
  state.googleBusy.add(name);
  render();
  try {
    const { updated, added } = await api.googleUpdate(name);
    toast(
      added
        ? t("{name}: {n} updated, {m} new", { name, n: updated, m: added })
        : tn(updated, "{name}: {n} style updated", "{name}: {n} styles updated", { name }),
    );
    return true;
  } catch (e) {
    toast(String(e), true);
    return false;
  } finally {
    state.googleBusy.delete(name);
    await reload();
    await loadGoogleInstalled();
  }
}

async function googleUpdateAll() {
  for (const { family } of googleUpdates()) if (!(await googleUpdate(family))) break;
}

/** Leaves the Google section for the matching library family. */
function showInLibrary(name: string) {
  const fam = libraryFamilyFor(name);
  if (!fam) return toast(t("Family not found in the library."), true);
  state.sidebar = "all";
  state.search = "";
  $<HTMLInputElement>("#search").value = "";
  render();
  selectFamily(fam.key);
  revealSelected("center");
}

function sidebarTitle(): string {
  const key = state.sidebar;
  if (state.navPicked.size > 1) {
    const n = state.navPicked.size;
    if (key.startsWith("col:")) return tn(n, "{n} collection", "{n} collections");
    if (key.startsWith("tag:")) return tn(n, "{n} tag", "{n} tags");
    return tn(n, "{n} smart set", "{n} smart sets");
  }
  const fixed: Record<string, string> = {
    all: t("All fonts"),
    starred: t("Favorites"),
    system: t("System fonts"),
    adobe: t("Adobe Fonts"),
    icons: t("Icon fonts"),
    library: t("Imported"),
    active: t("Active"),
    temporary: t("Temporarily active"),
    auto: t("Auto-activated"),
    inactive: t("Inactive"),
    recent: t("Recently added"),
    used: t("Recently used"),
    google: "Google Fonts",
    insights: t("Insights"),
  };
  if (fixed[key]) return fixed[key];
  if (key.startsWith("class:")) return classLabels()[key.slice(6)] ?? t("Classification");
  if (key.startsWith("sub:")) return subclassLabels()[key.slice(4)] ?? t("Classification");
  if (key.startsWith("tag:")) return state.lib?.tags.find((t) => t.id === key.slice(4))?.name ?? t("Tag");
  if (key.startsWith("set:")) return smartSet(key.slice(4))?.name ?? t("Smart set");
  return state.lib?.collections.find((c) => c.id === key.slice(4))?.name ?? t("Collection");
}

function formatOf(path: string): string {
  const ext = path.split(".").pop()?.toLowerCase();
  return ext === "otf" ? "OpenType (CFF)" : ext === "ttc" ? t("TrueType Collection") : ext === "otc" ? t("OpenType Collection") : "TrueType";
}

const dateOf = (seconds: number) =>
  seconds > 0 ? new Date(seconds * 1000).toLocaleDateString(dateLocale(), { day: "numeric", month: "short", year: "numeric" }) : "-";

const sizeOf = (bytes: number) =>
  bytes > 1024 * 1024 ? t("{n} MB", { n: (bytes / 1024 / 1024).toFixed(1) }) : t("{n} KB", { n: Math.max(1, Math.round(bytes / 1024)) });

// ------------------------------------------------------------------ data refresh & actions

/** Gives the menu bar (macOS) its texts in the interface language. */
function configureMenu() {
  const labels: Record<string, string> = {
    "title:file": t("File"),
    "title:fonts": t("Fonts"),
    "title:view": t("View"),
  };
  for (const s of SHORTCUTS) labels[s.id] = t(s.label);
  void api.setMenuLabels(labels).catch(() => {
    /* not running inside Tauri */
  });
}

/** The collections and tags a new library starts with, named in the interface language (English name → name). */
function defaultNames(): Record<string, string> {
  return {
    Projects: t("Projects"),
    "Brand identity": t("Brand identity"),
    "Web & screens": t("Web & screens"),
    "To try": t("To try"),
    Headings: t("Headings"),
    "Body text": t("Body text"),
    Handwritten: t("Handwritten"),
    Fancy: t("Fancy"),
    Variable: t("Variable"),
    Monospace: t("Monospace"),
    "Script & calligraphy": t("Script & calligraphy"),
  };
}

async function reload() {
  try {
    [state.lib, state.libraries] = await Promise.all([api.loadLibrary(), api.listLibraries()]);
  } catch (e) {
    toast(String(e), true);
    return;
  }
  await loadUsage();
  ruleCache.clear();
  queryCache.clear();
  rebuild();
  if (state.insights) loadInsights(false);
  const lib = state.lib;
  const gone =
    (state.sidebar.startsWith("col:") && !lib.collections.some((c) => `col:${c.id}` === state.sidebar)) ||
    (state.sidebar.startsWith("tag:") && !lib.tags.some((t) => `tag:${t.id}` === state.sidebar)) ||
    (state.sidebar.startsWith("set:") && !lib.smartSets.some((s) => `set:${s.id}` === state.sidebar));
  if (gone) state.sidebar = "all";
  render();
}

/** What was used lately. Without it the list still works: only "Recently used" stays empty. */
async function loadUsage() {
  try {
    state.usage = new Map((await api.usageRecent(USAGE_DAYS)).map((u) => [u.psName, u]));
  } catch {
    /* keeps the previous answer */
  }
}

/** How long ago, for a card: "2 h ago". */
function agoLabel(seconds: number): string {
  const minutes = Math.max(0, Math.round((Date.now() / 1000 - seconds) / 60));
  if (minutes < 1) return t("just now");
  if (minutes < 60) return t("{n} min ago", { n: minutes });
  if (minutes < 48 * 60) return t("{n} h ago", { n: Math.round(minutes / 60) });
  return t("{n} d ago", { n: Math.round(minutes / 1440) });
}

/** What was done with a family lately, for "Recently used". */
function usedLabel(fam: Family): string {
  const use = fam.used;
  if (!use) return "";
  const what = { activated: t("Turned on"), auto: t("Turned on for a document"), applied: t("Applied") }[use.kind];
  return `${what}${use.app ? ` · ${use.app}` : ""} · ${agoLabel(use.at)}`;
}

/** System fonts are scanned by the backend in the background; they arrive after the library. */
async function loadSystemFonts() {
  try {
    state.systemFaces = await api.systemFonts();
    state.systemPaths = new Set(state.systemFaces.map((f) => f.path));
  } catch (e) {
    toast(t("System fonts: {error}", { error: String(e) }), true);
  } finally {
    state.systemLoading = false;
    rebuild();
    render();
  }
}

async function run<T>(action: Promise<T>, success?: string): Promise<T | undefined> {
  try {
    const result = await action;
    if (Array.isArray(result) && result.length && typeof result[0] === "string") {
      toast((result as string[]).join("\n"), true);
    } else if (success) {
      toast(success);
    }
    return result;
  } catch (e) {
    toast(String(e), true);
    return undefined;
  } finally {
    await reload();
  }
}

/**
 * Favourites, tags and collections are stored in the library. Installed fonts are recorded
 * there on first use, by reference: their files stay where the OS put them.
 */
async function libraryAction(families: Family[], action: () => Promise<unknown>, success?: string) {
  if (!canEdit()) return;
  const paths = [...new Set(families.flatMap((f) => f.faces.filter(isSystemFace).map((x) => x.path)))];
  if (paths.length) {
    try {
      await api.importPaths(paths, false);
    } catch (e) {
      toast(String(e), true);
      return;
    }
  }
  await run(action(), success);
}

const setScope = (families: Family[], scope: Scope) => {
  const faces = families
    .flatMap((f) => f.faces)
    .filter((f) => f.available && !state.systemPaths.has(f.path))
    .map((f) => ({ path: f.path, faceIndex: f.faceIndex }));
  if (!faces.length) {
    const missing = families.every((f) => !f.paths.length);
    return toast(missing ? activationLabels().missing : t("System fonts are always active."));
  }
  return run(api.setFacesActivation(faces, scope));
};

const setStarred = (fam: Family, starred: boolean) => setStarredAll([fam], starred);

const setStarredAll = (families: Family[], starred: boolean) =>
  libraryAction(families, async () => {
    for (const fam of families) await api.setStarred(fam.name, starred);
  });

async function importPaths(paths: string[], folders = settings.folderCollections) {
  if (!paths.length || !canEdit()) return;
  // Type 1 fonts are converted to OpenType, which drops their hints: the user is asked first.
  const { type1 } = await api.importPreview(paths).catch(() => ({ type1: 0 }));
  let convertType1 = true;
  if (type1) {
    convertType1 = await ask(
      tn(
        type1,
        "{n} Type 1 font will be converted to OpenType to be imported. The conversion keeps the outlines and the names, but drops the hints, so the text may look less sharp on screen. Convert it?",
        "{n} Type 1 fonts will be converted to OpenType to be imported. The conversion keeps the outlines and the names, but drops the hints, so the text may look less sharp on screen. Convert them?",
      ),
      { title: "Typeshelf", okLabel: t("Convert"), cancelLabel: t("Skip them") },
    );
  }
  toast(t("Importing…"), false, 60_000);
  const summary = await run(api.importPaths(paths, settings.copyOnImport, folders, convertType1));
  if (!summary) return;
  const parts: string[] = [];
  if (summary.imported || !summary.versions) parts.push(tn(summary.imported, "{n} style imported", "{n} styles imported"));
  if (summary.versions) parts.push(tn(summary.versions, "{n} new version kept", "{n} new versions kept"));
  if (summary.skipped) parts.push(t("{n} already present", { n: summary.skipped }));
  if (summary.failures.length) parts.push(t("{n} unreadable", { n: summary.failures.length }));
  if (summary.switched) parts.push(tn(summary.switched, "{n} copy switched to the preferred format", "{n} copies switched to the preferred format"));
  if (summary.blocked.length) parts.push(tn(summary.blocked.length, "{n} web font blocked", "{n} web fonts blocked"));
  if (summary.unsupported.length) parts.push(unsupportedLabel(summary.unsupported));
  if (summary.collections) parts.push(tn(summary.collections, "{n} collection made", "{n} collections made"));
  toast(
    parts.join(" · "),
    summary.imported + summary.versions === 0 && (summary.failures.length > 0 || summary.blocked.length > 0 || summary.unsupported.length > 0),
  );
}

/** "3 files not supported (EOT, Type 1)": the formats Typeshelf does not read are named. */
function unsupportedLabel(files: string[]): string {
  const kinds = new Set(
    files.map((f) => {
      const ext = f.split(".").pop()?.toLowerCase() ?? "";
      return ["pfb", "pfa", "pfm", "afm"].includes(ext) ? "Type 1" : ext === "dfont" || ext === "suit" ? t("Mac font suitcase") : ext.toUpperCase();
    }),
  );
  return tn(files.length, "{n} file not supported", "{n} files not supported") + ` (${[...kinds].join(", ")})`;
}

/** Copies installed font files into the library folder. */
function copyToLibrary(families: Family[]) {
  toast(t("Copying…"), false, 60_000);
  run(api.importPaths([...new Set(families.flatMap((f) => f.paths))], true), t("Copied to the library"));
}

async function removeFamilies(families: Family[]) {
  if (!canEdit()) return;
  const names = families.map((f) => f.name).join(", ");
  const system = families.every((f) => f.system);
  const ok = await ask(
    system
      ? t("Forget the favorite, tags and collections of {names}? The font stays installed on the system.", { names })
      : t("Remove {names} from the library? The files copied by Typeshelf will go to the Trash.", { names }),
    {
      title: system ? t("Forget") : t("Remove from library"),
      kind: "warning",
      okLabel: system ? t("Forget") : t("Remove"),
      cancelLabel: t("Cancel"),
    },
  );
  if (ok) await run(api.removeFamilies(families.map((f) => f.name)));
}

async function promptText(title: string, value = ""): Promise<string | null> {
  const dialog = $<HTMLDialogElement>("#prompt-dialog");
  $("#prompt-title").textContent = title;
  const input = $<HTMLInputElement>("#prompt-input");
  input.value = value;
  dialog.returnValue = ""; // otherwise Escape would reuse the previous answer
  dialog.showModal();
  input.select();
  return new Promise((resolve) => {
    dialog.onclose = () => {
      dialog.onclose = null;
      resolve(dialog.returnValue === "ok" && input.value.trim() ? input.value.trim() : null);
    };
  });
}

async function newCollection(families: Family[] = [], parent: string | null = null) {
  if (!canEdit()) return;
  const name = await promptText(parent ? t("New subcollection") : t("New collection"));
  if (!name) return;
  const id = await run(api.createCollection(name));
  if (id && parent) {
    await run(api.moveCollection(id, parent));
    openCollections.add(parent);
    saveOpenCollections();
  }
  if (id && families.length) await libraryAction(families, () => api.addToCollection(id, families.map((f) => f.name)));
  if (id) {
    state.sidebar = `col:${id}`;
    render();
  }
}

async function newTag(smart: boolean, families: Family[] = [], parent: string | null = null) {
  if (!canEdit()) return;
  const draft = await editTag(
    smart ? (parent ? t("New smart subtag") : t("New smart tag")) : parent ? t("New subtag") : t("New tag"),
    { name: "", color: "blue", rule: smart ? { match: "all", conditions: [] } : null },
    countRule,
    (field) => (field === "subclass" ? subclassLabels() : classLabels()),
  );
  if (!draft) return;
  const id = await run(api.createTag(draft.name, draft.color, draft.rule && JSON.stringify(draft.rule)));
  if (!id) return;
  if (parent) {
    await run(api.moveTag(id, parent));
    openCollections.add(parent);
    saveOpenCollections();
  }
  if (!smart && families.length) await libraryAction(families, () => api.setTagged(id, families.map((f) => f.name), true));
  if (!families.length) {
    state.sidebar = `tag:${id}`;
    render();
  }
}

async function editExistingTag(tag: Tag) {
  const draft = await editTag(
    tag.rule !== null ? t("Edit smart tag") : t("Edit tag"),
    { name: tag.name, color: tag.color, rule: tag.rule !== null ? (parseRule(tag.rule) ?? { match: "all", conditions: [] }) : null },
    countRule,
    (field) => (field === "subclass" ? subclassLabels() : classLabels()),
  );
  if (draft) await run(api.updateTag(tag.id, draft.name, draft.color, draft.rule && JSON.stringify(draft.rule)));
}

/** A view that a smart set can be made from: not a set itself, and something narrows it. */
const canSaveSmartSet = () =>
  !isGoogle() && !isInsights() && !isIcons() && !state.sidebar.startsWith("set:") && (filterCount() > 0 || !!state.search.trim());

const currentQuery = () =>
  serializeQuery({ scope: state.sidebar, search: state.search, field: settings.searchIn, filter: state.filter });

function setSearch(value: string) {
  state.search = value;
  $<HTMLInputElement>("#search").value = value;
}

async function newSmartSet() {
  const query = currentQuery();
  const name = await promptText(t("New smart set"));
  if (!name) return;
  const id = await run(api.createSmartSet(name, query));
  if (!id) return;
  // The set now holds the conditions: leaving them on would filter it twice.
  state.filter = emptyFilter();
  setSearch("");
  state.sidebar = `set:${id}`;
  render();
}

/** Puts a set's scope, search and filters back in the interface, to adjust them. */
function showSmartSetFilters(set: SmartSet) {
  const query = parseQuery(set.query);
  if (!query) return;
  state.sidebar = query.scope;
  state.filter = query.filter;
  setSearch(query.search);
  settings.searchIn = query.field;
  state.showFilters = true;
  render();
}

/** ⌘ or Ctrl click adds an item to the ones ticked, Shift click ticks the items from the last one. Only collections, tags
 * and smart sets can be ticked, and one kind at a time. Returns false when the click is a plain one. */
function pickNav(key: string, range: boolean): boolean {
  const kind = key.slice(0, key.indexOf(":"));
  if (!["col", "tag", "set"].includes(kind)) return false;
  const here = state.sidebar.startsWith(`${kind}:`) ? state.sidebar : null;
  const set = new Set(state.navPicked.size ? state.navPicked : here ? [here] : []);
  if (range && here) {
    const keys = [...document.querySelectorAll<HTMLElement>(`#sidebar-nav [data-nav^="${kind}:"]`)].map((el) => el.dataset.nav!);
    const [a, b] = [keys.indexOf(here), keys.indexOf(key)];
    if (a >= 0 && b >= 0) keys.slice(Math.min(a, b), Math.max(a, b) + 1).forEach((k) => set.add(k));
  } else set.has(key) ? set.delete(key) : set.add(key);
  state.sidebar = set.has(key) ? key : ([...set].pop() ?? key);
  state.navPicked = set.size > 1 ? set : new Set();
  state.picked = new Set();
  state.compare = null;
  render();
  $("#family-list").scrollTop = 0;
  return true;
}

/** The menu of several items ticked in the sidebar. */
function navMenu(keys: string[]): (MenuItem | "-")[] {
  const kind = keys[0].slice(0, keys[0].indexOf(":")) as Kind | "set";
  const ids = keys.map((k) => k.slice(k.indexOf(":") + 1));
  const families = state.families.filter((f) => keys.some((k) => matches(f, k)));
  const items: (MenuItem | "-")[] = [
    { label: t("Activate their fonts"), action: () => setScope(families, "persistent") },
    { label: t("Activate temporarily"), action: () => setScope(families, "temporary") },
    { label: t("Deactivate their fonts"), action: () => setScope(families, "none") },
    "-",
  ];
  if (kind !== "set") items.push(...moveItems(kind, ids), "-");
  const label = kind === "col" ? tn(ids.length, "{n} collection", "{n} collections") : kind === "tag" ? tn(ids.length, "{n} tag", "{n} tags") : tn(ids.length, "{n} smart set", "{n} smart sets");
  items.push({
    label: t("Delete {what}…", { what: label }),
    danger: true,
    edit: true,
    action: async () => {
      const ok = await ask(t("Delete {what}? The fonts are not deleted.", { what: label }), {
        title: t("Delete {what}", { what: label }),
        kind: "warning",
        okLabel: t("Delete"),
        cancelLabel: t("Cancel"),
      });
      if (!ok) return;
      const remove = kind === "col" ? api.deleteCollection : kind === "tag" ? api.deleteTag : api.deleteSmartSet;
      void run(
        (async () => {
          for (const id of ids) await remove(id);
        })(),
      );
    },
  });
  return items;
}

function smartSetMenu(id: string): (MenuItem | "-")[] {
  const set = smartSet(id);
  if (!set) return [];
  return [
    { label: t("Activate the smart set"), action: () => setScope(familiesInSet(id), "persistent") },
    { label: t("Activate temporarily"), action: () => setScope(familiesInSet(id), "temporary") },
    { label: t("Deactivate the smart set"), action: () => setScope(familiesInSet(id), "none") },
    "-",
    { label: t("Show its filters"), action: () => showSmartSetFilters(set) },
    ...(canSaveSmartSet()
      ? [{ label: t("Replace with the current filters"), edit: true, action: () => run(api.updateSmartSet(id, set.name, currentQuery()), t("Smart set updated")) }]
      : []),
    {
      label: t("Rename…"),
      edit: true,
      action: async () => {
        const name = await promptText(t("Rename the smart set"), set.name);
        if (name) run(api.updateSmartSet(id, name, set.query));
      },
    },
    { label: t("Delete the smart set"), danger: true, action: () => run(api.deleteSmartSet(id)), edit: true },
  ];
}

function tagChip(tag: Tag) {
  return `<span class="chip" style="--c:${tagColor(tag.color)}" title="${esc(tag.name)}">${esc(tag.name)}</span>`;
}

// ------------------------------------------------------------------ libraries

/** Forgets what was on screen for the library that was open. */
async function showOpenedLibrary() {
  Object.assign(trail, { back: [], forward: [], current: null });
  state.sidebar = "all";
  state.selected = null;
  state.picked = new Set();
  state.navPicked = new Set();
  state.compare = null;
  state.faceId = null;
  state.insights = null;
  state.insightsSelected.clear();
  state.details.clear();
  state.languages.clear();
  await reload();
  $("#family-list").scrollTop = 0;
}

/** Runs a library change, then shows whichever library is open after it. */
async function libraryChange(change: () => Promise<unknown>, success?: string) {
  const before = state.lib?.id;
  await saveNote();
  try {
    await change();
    if (success) toast(success);
  } catch (e) {
    toast(String(e), true);
  }
  const [lib, libraries] = await Promise.all([api.loadLibrary(), api.listLibraries()]);
  if (lib.id !== before) return showOpenedLibrary();
  state.libraries = libraries;
  await reload();
}

async function newLibrary() {
  const path = await save({ title: t("New library"), defaultPath: `${t("My library")}.typeshelf` });
  if (path) await libraryChange(() => api.createLibrary(path, defaultNames()));
}

async function openLibraryPath(path: string) {
  await libraryChange(async () => {
    const { duplicateOf } = await api.openLibrary(path, false);
    if (!duplicateOf) return;
    const ok = await ask(t("This folder is a copy of the library at {path}. Open it as a separate library?", { path: duplicateOf }), {
      title: t("Open library"),
      okLabel: t("Open as a separate library"),
      cancelLabel: t("Cancel"),
    });
    if (ok) await api.openLibrary(path, true);
  });
}

async function openLibraryDialog() {
  // A .typeshelf folder acts as a file on macOS; elsewhere, the file inside it is picked.
  const path = await open({ title: t("Open library"), filters: [{ name: t("Typeshelf libraries"), extensions: ["typeshelf", "tslibrary"] }] });
  if (typeof path === "string") await openLibraryPath(path);
}

async function moveLibrary(library: LibraryInfo) {
  const parent = await open({ directory: true, title: t("Choose where to put the library") });
  if (typeof parent !== "string") return;
  toast(t("Moving the library…"), false, 600_000);
  await libraryChange(() => api.moveLibrary(library.id, parent), t("Library moved"));
}

function libraryMenu(): (MenuItem | "-")[] {
  const mac = /Mac/.test(navigator.userAgent);
  const current = state.libraries.find((l) => l.current);
  const items: (MenuItem | "-")[] = state.libraries.map((l) => ({
    label: `${l.current ? "✓" : "  "} ${l.name}${l.connected ? "" : ` (${t("Not connected")})`}`,
    action: () => {
      if (!l.current && l.connected) libraryChange(() => api.switchLibrary(l.id));
      else if (!l.current) openLibraryDialog(); // find where it went
    },
  }));
  items.push("-", { label: t("New library…"), action: newLibrary }, { label: t("Open library…"), action: openLibraryDialog });
  if (current) {
    items.push(
      "-",
      { label: mac ? t("Show in Finder") : t("Show in folder"), action: () => revealItemInDir(current.path).catch((e) => toast(String(e), true)) },
      { label: t("Move the library…"), action: () => moveLibrary(current) },
      {
        label: `${state.lib?.viewOnlyChoice ? "✓ " : ""}${t("Open as view-only on this computer")}`,
        action: () => libraryChange(() => api.setViewOnly(current.id, !state.lib?.viewOnlyChoice)),
      },
    );
  }
  const gone = state.libraries.filter((l) => !l.current && !l.connected);
  for (const l of gone) {
    items.push({ label: t("Remove “{name}” from this list", { name: l.name }), action: () => libraryChange(() => api.forgetLibrary(l.id)) });
  }
  return items;
}

/** Folders come and go (drives, sync services): the list is read again each time it is shown. */
async function showLibraryMenu(button: HTMLElement) {
  try {
    state.libraries = await api.listLibraries();
  } catch (e) {
    toast(String(e), true);
  }
  menuBelow(button, libraryMenu());
}

/** Libraries double-clicked in the file manager. */
async function openPending() {
  for (const path of await api.takePendingOpen()) await openLibraryPath(path);
}

const READ_ONLY_ERROR = "This library is view-only";
const UNREACHABLE_ERROR = "This library cannot be reached";

/** Whether the library can be changed. Says why not, for actions that menus cannot hide. */
function canEdit(): boolean {
  if (!state.lib?.readOnly) return true;
  toast(t("This library is view-only"), true);
  return false;
}

/** Changes made on other computers arrive in bursts, one journal at a time. */
let remoteReload: number | undefined;
function reloadSoon() {
  clearTimeout(remoteReload);
  remoteReload = window.setTimeout(reload, 300);
}

// ------------------------------------------------------------------ rendering: sidebar

function renderLibraryStatus() {
  const lib = state.lib;
  const status = $("#library-status");
  status.hidden = !lib;
  document.body.classList.toggle("read-only", !!lib?.readOnly);
  if (!lib) return;
  const shared = lib.sharedBy === "drive" ? t("External or network drive") : lib.sharedBy;
  const label = !lib.connected
    ? t("Not connected")
    : lib.readOnly
      ? t("View only")
      : lib.waiting
        ? t("Waiting for files")
        : (shared ?? t("Not synced"));
  const at = lib.lastChange && new Date(lib.lastChange.at * 1000).toLocaleString(dateLocale(), { dateStyle: "medium", timeStyle: "short" });
  const last = lib.lastChange ? t("Last change from {device} · {time}", { device: lib.lastChange.device, time: at! }) : "";
  status.innerHTML = `<span>${esc(label)}</span>${last ? `<span class="last-change" title="${esc(last)}">${esc(last)}</span>` : ""}`;
}

function render() {
  timed("sidebar", renderSidebar);
  renderList();
  renderDetail();
}

function renderSidebar() {
  $("#library-name").textContent = state.lib?.name ?? "";
  // What was ticked and is gone (deleted here or on another computer) drops out.
  if (state.navPicked.size) {
    const exists = (key: string) => {
      const id = key.slice(key.indexOf(":") + 1);
      return key.startsWith("col:") ? !!state.lib?.collections.some((c) => c.id === id) : key.startsWith("tag:") ? !!state.lib?.tags.some((t) => t.id === id) : !!smartSet(id);
    };
    const left = [...state.navPicked].filter(exists);
    state.navPicked = left.length > 1 && left.includes(state.sidebar) ? new Set(left) : new Set();
  }
  renderLibraryStatus();
  const count = (key: string): number | string => {
    if (key === "insights") return state.insights?.groups.length || "";
    if (key === "google") return state.google ? googleBase().length : state.googleLoading ? "…" : "";
    return state.systemLoading && (key === "system" || key === "all") ? "…" : countOf(key);
  };
  const item = (key: string, label: string, glyph: string, extra = "", cls = "") =>
    `<button class="nav-item${cls ? ` ${cls}` : ""}${state.sidebar === key || state.navPicked.has(key) ? " selected" : ""}" data-nav="${esc(key)}" ${extra}>
       ${glyph}<span class="nav-label">${esc(label)}</span>
       <span class="badge">${count(key)}</span>
     </button>`;
  const section = (label: string, action = "", attrs = "") => `<div class="nav-section" ${attrs}><span>${esc(label)}</span>${action}</div>`;

  const classes = Object.entries(classLabels())
    .filter(([k]) => countOf(`class:${k}`))
    .map(
      ([k, label]) =>
        item(`class:${k}`, label, icon("shapes")) +
        (SUBCLASSES[k] ?? [])
          .filter((sub) => countOf(`sub:${sub}`))
          .map((sub) => item(`sub:${sub}`, subclassLabels()[sub], "", "", "nav-sub"))
          .join(""),
    )
    .join("");

  // What is being shown is never hidden inside a closed one.
  const [shown, shownId] = state.sidebar.split(":");
  if (shown === "col" || shown === "tag") ancestorsOf(shownId, shown).forEach((id) => openCollections.add(id));
  /** Collections or tags, each with the fold that opens what it holds. */
  const tree = (kind: Kind, parent: string | null, depth: number): string => {
    const nested = nodesOf(kind).some((c) => c.parent);
    return childrenOf(parent, kind)
      .map((c) => {
        const inside = childrenOf(c.id, kind).length;
        const open = inside > 0 && openCollections.has(c.id);
        const fold = nested
          ? `<span class="fold${open ? " open" : ""}${inside ? "" : " none"}" data-fold="${esc(c.id)}" role="button" aria-expanded="${open}" aria-label="${esc(open ? t("Collapse") : t("Expand"))}">${inside ? icon("chevron", 12) : ""}</span>`
          : "";
        const style = `draggable="true" style="--depth:${depth}"`;
        const row =
          kind === "col"
            ? item(`col:${c.id}`, c.name, fold + icon("folder"), `data-collection="${esc(c.id)}" ${style}`)
            : (() => {
                const tg = c as Tag;
                const dot = `<span class="nav-swatch"><span class="tag-dot${tg.rule !== null ? " smart" : ""}" style="background:${tagColor(tg.color)};--c:${tagColor(tg.color)}"></span></span>`;
                const title = tg.rule !== null ? ` title="${esc(t("Smart tag: fills itself according to its rules"))}"` : "";
                return item(`tag:${tg.id}`, tg.name, fold + dot, `data-tag="${esc(tg.id)}" ${style}${title}`);
              })();
        return row + (open ? tree(kind, c.id, depth + 1) : "");
      })
      .join("");
  };
  const collections = tree("col", null, 0);
  const tags = tree("tag", null, 0);

  const smartSets = (state.lib?.smartSets ?? [])
    .map((s) => item(`set:${s.id}`, s.name, icon("smartSet"), `data-set="${esc(s.id)}"`))
    .join("");

  $("#sidebar-nav").innerHTML = `
    ${item("all", t("All fonts"), icon("all"))}
    ${item("starred", t("Favorites"), icon("star"))}
    ${item("system", t("System fonts"), icon("system"))}
    ${state.families.some((f) => f.adobe) ? item("adobe", t("Adobe Fonts"), icon("cloud")) : ""}
    ${countOf("icons") ? item("icons", t("Icon fonts"), icon("shapes")) : ""}
    ${item("library", t("Imported"), icon("imported"))}
    ${item("recent", t("Recently added"), icon("recent"))}
    ${item("used", t("Recently used"), icon("used"))}
    ${item("insights", t("Insights"), icon("insights"))}
    ${section(t("Status"))}
    ${item("active", t("Active"), icon("active"))}
    ${item("temporary", t("Temporary"), icon("temporary"))}
    ${item("auto", t("Auto-activated"), icon("auto"))}
    ${item("inactive", t("Inactive"), icon("inactive"))}
    ${settings.google ? section(t("Online")) + item("google", "Google Fonts", icon("globe")) : ""}
    ${classes ? section(t("Classification")) + classes : ""}
    ${smartSets ? section(t("Smart sets")) + smartSets : ""}
    ${section(t("Collections"), `<button id="new-collection" title="${esc(t("New collection"))}" aria-label="${esc(t("New collection"))}">${icon("plus", 14)}</button>`, "data-collections-top")}
    ${collections || `<p class="muted small nav-empty">${t("Create a collection, then drag cards into it.")}</p>`}
    ${section(t("Tags"), `<button id="new-tag" title="${esc(t("New tag"))}" aria-label="${esc(t("New tag"))}">${icon("plus", 14)}</button>`, "data-tags-top")}
    ${tags || `<p class="muted small nav-empty">${t("Smart tags fill themselves according to your rules.")}</p>`}
  `;
}

// ------------------------------------------------------------------ rendering: filters

const searchInLabels = (): Record<SearchIn, string> => ({
  any: t("All fields"),
  family: t("Family"),
  style: t("Style"),
  ps: t("PostScript name"),
  designer: t("Designer"),
  foundry: t("Foundry"),
  note: t("Note"),
});

/** The button that chooses where the search looks: lit when it is limited to one field. */
function renderSearchIn() {
  const button = $("#search-in");
  button.hidden = isGoogle();
  button.classList.toggle("on", settings.searchIn !== "any");
  button.title = `${t("Search in")}: ${searchInLabels()[settings.searchIn]}`;
}

function renderFilterBar() {
  renderSearchIn();
  const bar = $("#filter-bar");
  const layout = settings.filterLayout;
  bar.hidden = !state.showFilters && !(layout.pinned.length && !isGoogle());
  const n = filterCount();
  const button = $("#filter-button");
  button.classList.toggle("on", state.showFilters || n > 0);
  button.dataset.count = n ? String(n) : "";
  if (bar.hidden) return;
  if (isGoogle()) return renderGoogleFilterBar(bar, n);
  const f = state.filter;
  const seg = (name: string, value: string, options: [string, string][]) =>
    `<div class="segmented small-seg">${options
      .map(([v, l]) => `<button type="button" data-filter="${name}" data-value="${v}" class="${value === v ? "on" : ""}">${l}</button>`)
      .join("")}</div>`;
  const chip = (name: string, value: string, label: string, on: boolean, title = "") =>
    `<button type="button" class="filter-chip${on ? " on" : ""}" data-filter="${name}" data-value="${esc(value)}"${title ? ` title="${esc(title)}"` : ""}>${esc(label)}</button>`;
  const groups: Record<string, string> = {
    status: `<div class="filter-group"><span class="filter-label">${t("Status")}</span>${seg("status", f.status, [
      ["any", t("All")],
      ["active", t("Active")],
      ["temporary", t("Temporary")],
      ["inactive", t("Inactive")],
    ])}</div>`,
    source: `<div class="filter-group"><span class="filter-label">${t("Source")}</span>${seg("source", f.source, [
      ["any", t("All")],
      ["system", t("System")],
      ["library", t("Imported")],
    ])}</div>`,
    class: `<div class="filter-group"><span class="filter-label">${t("Classification")}</span>
      ${Object.entries(classLabels())
        .filter(([k]) => state.families.some((fam) => fam.classification === k))
        .map(([k, l]) => chip("class", k, l, f.classes.has(k)))
        .join("")}
    </div>`,
    subclasses: subclassGroup(chip),
    properties: `<div class="filter-group"><span class="filter-label">${t("Properties")}</span>
      ${chip("variable", "1", t("Variable fonts"), f.variable)}
      ${chip("mono", "1", t("Monospaced"), f.mono)}
      ${chip("italic", "1", t("With italic"), f.italic)}
    </div>`,
    weight: rangeGroup("weight", t("Weight"), f.weight, WEIGHT_SCALE, 100, [
      ["light", t("Light")],
      ["regular", t("Regular")],
      ["bold", t("Bold")],
    ]),
    width: rangeGroup("width", t("Width"), f.width, WIDTH_SCALE, 1, [
      ["narrow", t("Narrow")],
      ["normal", t("Normal")],
      ["wide", t("Wide")],
    ]),
    ...traitGroups(chip),
    features: featureGroup(chip),
  };
  const ids = Object.keys(groups).filter((id) => groups[id]);
  state.filterIds = ids;
  // Collapsed, the bar only holds the pinned groups.
  const shown = arrangeGroups(ids, layout).filter((id) => state.showFilters || layout.pinned.includes(id));
  const arranged = layout.order.length > 0 || layout.pinned.length > 0;
  bar.innerHTML = `
    ${shown.map((id) => groupControls(id, groups[id], layout.pinned.includes(id))).join("")}
    ${state.showFilters && canSaveSmartSet() ? `<button type="button" class="filter-chip" data-filter="save">${t("Save as smart set…")}</button>` : ""}
    ${n ? `<button type="button" class="link" data-filter="reset">${t("Reset")}</button>` : ""}
    ${state.showFilters && arranged ? `<button type="button" class="link" data-filter="resetLayout">${t("Reset the layout")}</button>` : ""}`;
}

/** Marks a group with its id and puts a pin and a grip after its label. */
function groupControls(id: string, html: string, pinned: boolean): string {
  const controls = `<button type="button" class="filter-pin${pinned ? " on" : ""}" data-filter="pin" data-value="${id}" title="${esc(pinned ? t("Unpin") : t("Keep in view"))}" aria-label="${esc(pinned ? t("Unpin") : t("Keep in view"))}" aria-pressed="${pinned}">${icon("pin", 12)}</button><span class="filter-grip" draggable="true" data-drag="${id}" title="${esc(t("Drag to reorder"))}">⠿</span>`;
  return html
    .replace(/^(\s*)<div /, `$1<div data-group="${id}" `)
    .replace(/(<span class="filter-label">[^<]*<\/span>)/, `$1${controls}`);
}

type RangeName = "weight" | "width" | "styles";

const rangePresets: Record<RangeName, Record<string, Range>> = { weight: WEIGHT_PRESETS, width: WIDTH_PRESETS, styles: STYLES_PRESETS };
const rangeScales: Record<RangeName, Range> = { weight: WEIGHT_SCALE, width: WIDTH_SCALE, styles: STYLES_SCALE };

function rangeText(name: RangeName, value: Range): string {
  if (sameRange(value, rangeScales[name])) return t("All");
  const shown = (v: number) => (name === "width" ? `${WIDTH_PERCENT[v - 1]}%` : name === "styles" && v === STYLES_SCALE[1] ? `${v}+` : String(v));
  const [from, to] = value.map(shown);
  return from === to ? from : `${from} – ${to}`;
}

function rangeGroup(name: RangeName, label: string, value: Range, scale: Range, step: number, presets: [string, string][]) {
  const input = (end: 0 | 1, hint: string) =>
    `<input type="range" data-range="${name}" data-end="${end}" min="${scale[0]}" max="${scale[1]}" step="${step}" value="${value[end]}" aria-label="${esc(`${label}: ${hint}`)}">`;
  return `<div class="filter-group"><span class="filter-label">${esc(label)}</span>
    <div class="range-dual" style="${rangeStyle(value, scale)}">${input(0, t("minimum"))}${input(1, t("maximum"))}</div>
    <span class="range-value" data-range-value="${name}">${esc(rangeText(name, value))}</span>
    ${presets
      .map(
        ([key, text]) =>
          `<button type="button" class="filter-chip${sameRange(value, rangePresets[name][key]) ? " on" : ""}" data-filter="${name}" data-value="${key}">${esc(text)}</button>`,
      )
      .join("")}
  </div>`;
}

const rangeStyle = (value: Range, [min, max]: Range) =>
  `--from:${((value[0] - min) / (max - min)) * 100}%;--to:${((value[1] - min) / (max - min)) * 100}%`;

const FEATURES_SHOWN = 12;
const SCRIPTS_SHOWN = 8;

type Chip = (name: string, value: string, label: string, on: boolean, title?: string) => string;

/** Chips of one measured trait; a trait no font has is left out, but a ticked one stays. */
function traitGroup(chip: Chip, label: string, name: SetFilter, options: Record<string, string>, countKey?: string, order?: string[]) {
  const wanted = state.filter[name];
  const entries = Object.entries(options).filter(([value]) => !countKey || state.traitCounts.get(`${countKey}:${value}`) || wanted.has(value));
  if (order) entries.sort(([a], [b]) => order.indexOf(a) - order.indexOf(b));
  if (!entries.length) return "";
  return `<div class="filter-group"><span class="filter-label">${esc(label)}</span>
    ${entries.map(([value, text]) => chip(name, value, text, wanted.has(value), countKey ? tn(state.traitCounts.get(`${countKey}:${value}`) ?? 0, "{n} family", "{n} families") : "")).join("")}
  </div>`;
}

/** The finer classes, only those of the ticked classes when some are ticked. */
function subclassGroup(chip: Chip) {
  const classes = state.filter.classes;
  const options = Object.fromEntries(
    Object.entries(SUBCLASSES)
      .filter(([category]) => !classes.size || classes.has(category))
      .flatMap(([, subs]) => subs.map((sub) => [sub, subclassLabels()[sub]])),
  );
  return traitGroup(chip, t("Fine classification"), "subclasses", options, "sub");
}

/** x-height, contrast, figures, slant, scripts, format, technology, tags and the number of styles. */
function traitGroups(chip: Chip): Record<string, string> {
  const f = state.filter;
  const scripts = scriptLabels();
  const byCount = Object.keys(scripts).sort(
    (a, b) => (state.traitCounts.get(`script:${b}`) ?? 0) - (state.traitCounts.get(`script:${a}`) ?? 0) || a.localeCompare(b),
  );
  const present = byCount.filter((s) => state.traitCounts.get(`script:${s}`) || f.scripts.has(s));
  const shown = state.allScripts ? present : present.filter((s, i) => i < SCRIPTS_SHOWN || f.scripts.has(s));
  const scriptChips = Object.fromEntries(shown.map((s) => [s, scripts[s]]));
  const tags = Object.fromEntries((state.lib?.tags ?? []).map((tag) => [tag.id, tag.name]));
  const more =
    present.length > SCRIPTS_SHOWN
      ? `<button type="button" class="link" data-filter="allScripts">${state.allScripts ? t("Fewer") : t("More scripts…")}</button>`
      : "";
  return {
    xHeight: traitGroup(chip, t("x-height"), "xHeight", levelLabels()),
    contrast: traitGroup(chip, t("Contrast"), "contrast", levelLabels()),
    figures: traitGroup(chip, t("Figures"), "figures", figureLabels()),
    slant: traitGroup(chip, t("Slant"), "slant", slantLabels()),
    scripts: traitGroup(chip, t("Writing system"), "scripts", scriptChips, "script", shown) + more,
    formats: traitGroup(chip, t("Format"), "formats", formatLabels(), "format"),
    technologies: traitGroup(chip, t("Technology"), "technologies", technologyLabels(), "tech"),
    styles: rangeGroup("styles", t("Styles"), f.styles, STYLES_SCALE, 1, [
      ["single", t("One style")],
      ["few", t("2–6")],
      ["many", t("7 or more")],
    ]),
    tags: traitGroup(chip, t("Tags"), "tags", tags),
  };
}

/** Features a designer picks come first; the layout plumbing most fonts carry comes last. */
function featureGroup(chip: (name: string, value: string, label: string, on: boolean, title?: string) => string) {
  const selected = state.filter.features;
  const rank = (tag: string) => (DEFAULT_ON.has(tag) ? 2 : featureNames()[tag] ? 0 : 1);
  const tags = [...new Set([...state.featureCounts.keys(), ...selected])].sort(
    (a, b) => rank(a) - rank(b) || (state.featureCounts.get(b) ?? 0) - (state.featureCounts.get(a) ?? 0) || a.localeCompare(b),
  );
  if (!tags.length) return "";
  const shown = state.allFeatures ? tags : tags.filter((tag, i) => i < FEATURES_SHOWN || selected.has(tag));
  return `<div class="filter-group filter-features"><span class="filter-label">OpenType</span>
    ${shown
      .map((tag) => {
        const name = featureLabel(tag);
        const count = state.featureCounts.get(tag) ?? 0;
        return chip("feature", tag, name === tag ? tag : `${name} · ${tag}`, selected.has(tag), tn(count, "{n} family", "{n} families"));
      })
      .join("")}
    ${tags.length > FEATURES_SHOWN ? `<button type="button" class="link" data-filter="allFeatures">${state.allFeatures ? t("Fewer") : t("More…")}</button>` : ""}
  </div>`;
}

/** Sliders update in place while they move: redrawing the bar would drop the drag. */
function applyRange(input: HTMLInputElement) {
  const name = input.dataset.range as RangeName;
  const end = Number(input.dataset.end) as 0 | 1;
  const value = state.filter[name];
  value[end] = Number(input.value);
  // The two thumbs push each other instead of crossing.
  const other = end === 0 ? 1 : 0;
  value[other] = end === 0 ? Math.max(value[0], value[1]) : Math.min(value[0], value[1]);
  const group = input.parentElement!;
  group.querySelector<HTMLInputElement>(`[data-end="${other}"]`)!.value = String(value[other]);
  group.setAttribute("style", rangeStyle(value, rangeScales[name]));
  $(`[data-range-value="${name}"]`).textContent = rangeText(name, value);
}

function renderGoogleFilterBar(bar: HTMLElement, n: number) {
  const f = state.googleFilter;
  const chip = (name: string, value: string, label: string, on: boolean) =>
    `<button type="button" class="filter-chip${on ? " on" : ""}" data-gfilter="${name}" data-value="${value}">${esc(label)}</button>`;
  bar.innerHTML = `
    <div class="filter-group"><span class="filter-label">${t("Category")}</span>
      ${Object.entries(googleClassLabels())
        .map(([k, l]) => chip("class", k, l, f.classes.has(k)))
        .join("")}
    </div>
    <div class="filter-group"><span class="filter-label">${t("Features")}</span>
      ${chip("variable", "1", t("Variable fonts"), f.variable)}
      ${chip("italic", "1", t("With italic"), f.italic)}
      ${chip("hideInstalled", "1", t("Hide the ones already present"), f.hideInstalled)}
    </div>
    ${n ? `<button type="button" class="link" data-gfilter="reset">${t("Reset")}</button>` : ""}`;
}

// ------------------------------------------------------------------ rendering: family list

function renderList() {
  trackView();
  timed("list", drawList);
}

/** Notes where the interface is. A move to another sidebar item or Insights view becomes a step Back can undo. */
function trackView() {
  const now: Place = { sidebar: state.sidebar, navPicked: [...state.navPicked], insightsView: state.insightsView, selected: state.selected };
  const before = trail.current;
  if (before && viewKey(before) !== viewKey(now) && !trail.restoring) {
    trail.back.push(before);
    if (trail.back.length > HISTORY_MAX) trail.back.shift();
    trail.forward = [];
  }
  if (!before || viewKey(before) !== viewKey(now)) trail.current = now;
  else before.selected = now.selected;
  syncHistoryButtons();
}

function syncHistoryButtons() {
  $<HTMLButtonElement>("#back-button").disabled = trail.back.length === 0;
  $<HTMLButtonElement>("#forward-button").disabled = trail.forward.length === 0;
}

/** Whether what a step shows is still there (a collection deleted meanwhile is not). */
function viewExists(view: Place): boolean {
  const lib = state.lib;
  const there = (key: string) => {
    const id = key.slice(key.indexOf(":") + 1);
    if (key.startsWith("col:")) return !!lib?.collections.some((c) => c.id === id);
    if (key.startsWith("tag:")) return !!lib?.tags.some((tg) => tg.id === id);
    if (key.startsWith("set:")) return !!smartSet(id);
    return key !== "google" || settings.google;
  };
  return there(view.sidebar) && view.navPicked.every(there);
}

/** Back (-1) or Forward (1): the nearest step still there. */
function goHistory(direction: -1 | 1) {
  const from = direction < 0 ? trail.back : trail.forward;
  const into = direction < 0 ? trail.forward : trail.back;
  let view: Place | undefined;
  while ((view = from.pop()) && !viewExists(view));
  if (!view) return syncHistoryButtons();
  if (trail.current) into.push(trail.current);
  trail.restoring = true;
  try {
    state.sidebar = view.sidebar;
    state.navPicked = view.navPicked.length > 1 ? new Set(view.navPicked) : new Set();
    state.insightsView = view.insightsView;
    state.insightsSelected.clear();
    state.picked = new Set();
    state.compare = null;
    if (view.selected && (view.selected.startsWith("g:") || familyByKey(view.selected))) state.selected = view.selected;
    if (isInsights()) loadInsights(false);
    if (state.sidebar === "google" && !state.google) loadGoogle();
    render();
    $("#family-list").scrollTop = 0;
  } finally {
    trail.restoring = false;
  }
}

function drawList() {
  $(".list-pane").classList.toggle("is-insights", isInsights());
  $("#family-list").classList.toggle("insights", isInsights());
  if (state.compare) {
    // A style that is gone (the library changed) leaves the comparison, which closes below two.
    state.compare.items = state.compare.items.filter((item) => faceById(item.face));
    if (state.compare.items.length < 2) state.compare = null;
  }
  $("#family-list").classList.toggle("compare", !!state.compare);
  renderDesignBar();
  if (state.compare) {
    familyList.stop();
    return renderCompare();
  }
  $("#family-list").classList.toggle("icons", isIcons());
  if (isInsights() || isGoogle() || isIcons()) familyList.stop();
  if (isInsights()) return renderInsights();
  if (isIcons()) return renderIcons();
  renderFilterBar();
  if (isGoogle()) return renderGoogleList();
  const families = visibleFamilies();
  prunePicked(families.map((f) => f.key));
  $("#list-title").textContent = sidebarTitle();
  // With a filter or a search, say how many of the families in view are left.
  const narrowed = filterCount() > 0 || state.search.trim() !== "";
  const inView = narrowed ? state.families.filter(inSidebar).length : families.length;
  $("#list-subtitle").textContent =
    state.systemLoading && (state.sidebar === "all" || state.sidebar === "system")
      ? t("reading installed fonts…")
      : narrowed
        ? tn(inView, "{n} of {total} family", "{n} of {total} families", { n: families.length, total: inView })
        : tn(families.length, "{n} family", "{n} families");
  const list = $("#family-list");
  list.style.setProperty("--preview-size", `${state.previewSize}px`);
  list.classList.toggle("rows", settings.view === "rows");
  const empty = (html: string) => {
    familyList.stop();
    list.classList.add("is-empty");
    list.innerHTML = `<div class="empty">${html}</div>`;
  };

  if (!families.length) {
    if (state.systemLoading && state.sidebar === "system") return empty(`<p>${t("Reading installed fonts…")}</p>`);
    if (state.sidebar === "library" && !state.families.some((f) => f.inLibrary && !f.system)) {
      return empty(`<div class="empty-icon">${icon("drop", 44)}</div>
        <h2>${t("No imported fonts yet")}</h2>
        <p>${t("Drag files or folders into the window. Fonts that are already installed are under “System fonts”.")}</p>
        <button class="primary" data-action="import">${t("Import fonts…")}</button>`);
    }
    return empty(`<div class="empty-icon">${icon("search", 40)}</div><h2>${t("No results")}</h2>
      <p>${filterCount() || state.search ? t("No family matches the search or the filters.") : t("No family matches.")}</p>
      ${filterCount() ? `<button data-filter="reset">${t("Reset the filters")}</button>` : ""}`);
  }

  list.classList.remove("is-empty");
  updateDesignContext();
  showFamilies(families);
}

/** A card, or in the table view a family row or one of its styles. */
interface ListItem {
  fam: Family;
  face?: Face;
}

const familyList: VirtualList = new VirtualList($("#family-list"), () =>
  loadWaiting($("#family-list"), state.lib?.id ?? "", () => familyList.moving),
);
familyList.onDraw = scheduleMissing;
let listItems: ListItem[] = [];

const CARD_MIN_WIDTH = 290;
const CARD_GAP = 14;

/** Shows or hides a column of the table, or puts one in another place. */
function setColumns(columns: ColumnId[]) {
  settings.listColumns = columns;
  renderList();
}

function columnsMenu(at: HTMLElement | { x: number; y: number }) {
  const defs = columnDefs();
  const shown = settings.listColumns;
  const items: (MenuItem | "-")[] = [{ label: t("Columns"), header: true }, ...ALL_COLUMNS.map((id) => ({
    label: `${shown.includes(id) ? "✓ " : "   "}${id === "star" ? t("Favorites") : defs[id].label}`,
    action: () => setColumns(shown.includes(id) ? shown.filter((c) => c !== id) : [...shown, id]),
  })), "-", { label: t("Restore the default columns"), action: () => setColumns(DEFAULT_COLUMNS) }];
  if (at instanceof HTMLElement) menuBelow(at, items);
  else showMenu(at.x, at.y, items);
}

function showFamilies(families: Family[]) {
  const rows = settings.view === "rows";
  listItems = rows
    ? families.flatMap((fam) => (state.expanded.has(fam.key) ? [{ fam }, ...fam.faces.map((face) => ({ fam, face }))] : [{ fam }]))
    : families.map((fam) => ({ fam }));
  const items = listItems;
  const list = $("#family-list");
  list.style.setProperty("--cols", gridTemplate(settings.listColumns));
  list.style.setProperty("--table-min", `${tableMinWidth(settings.listColumns)}px`);
  const html = ({ fam, face }: ListItem) => (!rows ? renderCard(fam) : face ? renderFaceRow(fam, face) : renderRow(fam));
  familyList.show({
    count: items.length,
    items: (from, to) => items.slice(from, to).map(html).join(""),
    columns: rows ? () => 1 : (width) => Math.max(1, Math.floor((width + CARD_GAP) / (CARD_MIN_WIDTH + CARD_GAP))),
    gap: rows ? 0 : CARD_GAP,
    wrapClass: rows ? "table" : "",
    itemsClass: rows ? "" : "cards",
    head: rows ? tableHead() : undefined,
  });
}

/** Brings the selected family on screen. */
function revealSelected(block: "nearest" | "center") {
  if (!familyList.active) return $("#family-list").querySelector<HTMLElement>(".selected")?.scrollIntoView({ block });
  const index = listItems.findIndex((item) => !item.face && item.fam.key === state.selected);
  if (index >= 0) familyList.reveal(index, block);
}

const previewObserver =
  "IntersectionObserver" in window
    ? new IntersectionObserver(
        (entries) => {
          for (const entry of entries) {
            if (!entry.isIntersecting) continue;
            const el = entry.target as HTMLElement;
            previewObserver?.unobserve(el);
            if (el.dataset.action === "gf-more") {
              state.googleLimit += GOOGLE_PAGE;
              renderList();
              continue;
            }
            const g = googleByName(el.dataset.gfamily ?? "");
            if (g) loadPreview(g);
          }
        },
        { root: document.querySelector("#family-list"), rootMargin: "600px 0px" },
      )
    : null;

function renderGoogleList() {
  const list = $("#family-list");
  list.style.setProperty("--preview-size", `${state.previewSize}px`);
  list.classList.toggle("rows", settings.view === "rows");
  previewObserver?.disconnect();
  const f = state.googleFilter;
  const query = [state.search, state.googleSort, settings.googleCjk, [...f.classes].join(), f.variable, f.italic, f.hideInstalled].join("|");
  if (query !== state.googleQuery) {
    state.googleQuery = query;
    state.googleLimit = GOOGLE_PAGE;
  }
  const families = state.google ? visibleGoogle() : [];
  $("#list-title").textContent = "Google Fonts";
  $("#list-subtitle").textContent = state.google
    ? `${tn(families.length, "{n} family", "{n} families")}${filterCount() || state.search ? ` ${t("(filtered)")}` : ""} · ${t("free and open source")}`
    : "";
  const empty = (html: string) => {
    list.classList.add("is-empty");
    list.innerHTML = `<div class="empty">${html}</div>`;
  };
  if (!state.google) {
    if (state.googleError)
      return empty(`<div class="empty-icon">${icon("cloud", 44)}</div><h2>${t("Catalog unavailable")}</h2>
        <p>${esc(state.googleError)}</p><button class="primary" data-action="gf-retry">${t("Try again")}</button>`);
    return empty(`<div class="empty-icon">${icon("globe", 44)}</div><h2>${t("Loading the Google Fonts catalog…")}</h2>
      <p>${t("Over 1,800 open source families, to download and activate in one click.")}</p>`);
  }
  if (!families.length)
    return empty(`<div class="empty-icon">${icon("search", 40)}</div><h2>${t("No results")}</h2>
      <p>${t("No Google Fonts family matches the search or the filters.")}</p>
      ${filterCount() ? `<button data-gfilter="reset">${t("Reset the filters")}</button>` : ""}`);

  list.classList.remove("is-empty");
  const installed = installedNames();
  const shown = families.slice(0, state.googleLimit);
  const rest = families.length - shown.length;
  const updates = googleUpdates();
  const banner = updates.length
    ? `<div class="gf-updates"><span>${icon("refresh", 14)} ${tn(updates.length, "Google changed {n} family you downloaded", "Google changed {n} families you downloaded")}</span><button data-action="gf-update-all"${state.googleBusy.size ? " disabled" : ""}>${t("Update all")}</button></div>`
    : "";
  list.innerHTML =
    banner +
    shown.map((g) => renderGoogleCard(g, isInstalled(g, installed))).join("") +
    (rest > 0 ? `<button class="more-button" data-action="gf-more">${t("Show more ({n} left)", { n: rest })}</button>` : "");
  list.querySelectorAll<HTMLElement>("[data-gfamily], [data-action='gf-more']").forEach((el) => previewObserver?.observe(el));
  if (!previewObserver) shown.forEach((g) => loadPreview(g));
}

function googleAction(g: GoogleFamily, installed: boolean, big = false): string {
  if (state.googleBusy.has(g.family)) return `<span class="gf-busy"><span class="spinner"></span>${t("Downloading…")}</span>`;
  if (installed && state.googleInstalled.get(g.family)?.updateAvailable)
    return `<button class="gf-get${big ? " primary" : ""}" data-action="gf-update" title="${esc(t("Google changed this family since it was downloaded"))}">${icon("refresh", 14)}${t("Update")}</button>`;
  if (installed)
    return `<button class="gf-installed" data-action="gf-show" title="${esc(t("Show in the library"))}">${icon("active", 13)}${t("In the library")}</button>`;
  return `<button class="gf-get${big ? " primary" : ""}" data-action="gf-install" title="${esc(t("Download every style and activate them"))}">${icon("cloud", 14)}${big ? t("Install and activate") : t("Install")}</button>`;
}

function renderGoogleCard(g: GoogleFamily, installed: boolean): string {
  return `<div class="font-card gf-card${state.selected === `g:${g.family}` ? " selected" : ""}" data-family="g:${esc(g.family)}" data-gfamily="${esc(g.family)}">
    <div class="card-head">
      <span class="card-name">${esc(g.family)}</span>
      <span class="card-meta">· ${tn(g.styles.length, "{n} style", "{n} styles")} · ${esc(categoryLabel(g))}</span>
      ${g.axes.length ? `<span class="pill">VAR</span>` : ""}
      <span class="card-actions">${googleAction(g, installed)}</span>
    </div>
    <div class="preview" style="font-family:${cssFamily(g)}">${esc(state.previewText || g.family)}</div>
  </div>`;
}

function renderGoogleDetail(pane: HTMLElement, g: GoogleFamily) {
  loadPreview(g, true);
  const installed = isInstalled(g);
  const font = cssFamily(g);
  const text = esc(state.previewText || g.family);
  const rank = g.popularity < 4_000_000_000 ? t("No. {rank} of {total}", { rank: g.popularity, total: state.google?.families.length ?? "?" }) : null;
  const rows: [string, string | null][] = [
    [t("Category"), categoryLabel(g)],
    [t("Designers"), g.designers.join(", ") || null],
    [t("Styles"), String(g.styles.length)],
    [t("Variable axes"), g.axes.map((a) => `${a.tag} ${a.min}–${a.max}`).join(", ") || null],
    [t("Scripts"), g.subsets.join(", ") || null],
    [t("Published"), g.dateAdded ? new Date(g.dateAdded).toLocaleDateString(dateLocale(), { day: "numeric", month: "short", year: "numeric" }) : null],
    [t("Popularity"), rank],
    [t("License"), t("Open source (Open Font License or Apache)")],
  ];
  pane.innerHTML = `
    <header class="detail-head">
      <div class="detail-top" data-tauri-drag-region>
        <div class="detail-name">
          <strong>${esc(g.family)}</strong>
          <span class="muted">Google Fonts</span>
        </div>
        <button class="tool" data-action="close" title="${esc(t("Close the details"))}" aria-label="${esc(t("Close the details"))}">${icon("close")}</button>
      </div>
      <div class="hero" style="font-family:${font}">Aa</div>
      <div class="status-line">
        ${googleAction(g, installed, true)}
        ${installed || state.googleBusy.has(g.family) ? "" : `<button data-action="gf-download" title="${esc(t("Add to the library without activating"))}">${t("Download only")}</button>`}
      </div>
    </header>
    <div class="detail-body">
      <div class="styles">
        ${g.styles
          .map((key) => {
            const s = parseStyle(key);
            return `<div class="style-row gf-style"><div class="muted small">${esc(styleLabel(key))} · ${s.weight}${s.italic ? ` · ${t("italic")}` : ""}</div>
              <div class="style-preview" style="font-family:${font};font-weight:${s.weight};font-style:${s.italic ? "italic" : "normal"};font-size:${state.previewSize}px">${text}</div></div>`;
          })
          .join("")}
      </div>
      <h3>${t("Specimen")}</h3>
      <p class="gf-specimen" style="font-family:${font}">${esc(specimen().paragraphs[0])}</p>
      <dl class="info">${rows
        .filter(([, v]) => v)
        .map(([k, v]) => `<dt>${k}</dt><dd>${esc(v)}</dd>`)
        .join("")}</dl>
      <p class="muted small">${t("The preview is served by Google. Once installed, the family joins your library (the “Google Fonts” folder) and works offline.")}</p>
    </div>`;
}

// ------------------------------------------------------------------ insights: duplicates & conflicts

const isInsights = () => state.sidebar === "insights";
const isIcons = () => state.sidebar === "icons";

let insightsRequest = 0;

async function loadInsights(refresh: boolean) {
  const request = ++insightsRequest;
  try {
    const found = await api.insights(refresh);
    if (request !== insightsRequest) return;
    state.insights = found;
    state.insightsError = null;
    // Forget ticked files that are no longer listed.
    const listed = new Set(found.groups.flatMap((g) => g.copies.map((c) => c.path)));
    state.insightsSelected = new Set([...state.insightsSelected].filter((p) => listed.has(p)));
  } catch (e) {
    if (request !== insightsRequest) return;
    state.insightsError = String(e);
  }
  renderSidebar();
  if (isInsights()) renderList();
}

const insightsGroups = () => (state.insights?.groups ?? []).filter((g) => state.insightsView !== "conflicts" || g.conflict);

const locationLabels = (): Record<DuplicateCopy["location"], string> => ({
  library: t("Library"),
  imported: t("Imported file"),
  user: t("User folder"),
  system: t("System"),
});

function renderInsights() {
  $("#filter-bar").hidden = true;
  previewObserver?.disconnect();
  const list = $("#family-list");
  list.classList.remove("rows");
  const data = state.insights;
  const view = state.insightsView;
  const titles: Record<InsightsView, string> = {
    overview: t("Insights"),
    conflicts: t("Conflicts"),
    duplicates: t("Duplicates"),
    others: t("Activated by other apps"),
    merge: t("Families to merge"),
  };
  $("#list-title").textContent = titles[view];
  const groups = insightsGroups();
  const counted = view === "others" ? data?.others.length : view === "merge" ? data?.merges.length : groups.length;
  $("#list-subtitle").textContent =
    data && view !== "overview"
      ? view === "merge"
        ? tn(counted ?? 0, "{n} group", "{n} groups")
        : tn(counted ?? 0, "{n} font", "{n} fonts")
      : "";
  list.classList.toggle("is-empty", !data);
  if (!data) {
    list.innerHTML = state.insightsError
      ? `<div class="empty"><p>${esc(state.insightsError)}</p><button data-insights="retry">${t("Try again")}</button></div>`
      : `<div class="empty"><p>${t("Looking for duplicates…")}</p></div>`;
    return;
  }
  list.innerHTML =
    view === "overview"
      ? renderInsightsOverview(data)
      : view === "others"
        ? renderInsightsOthers(data)
        : view === "merge"
          ? renderInsightsMerge(data)
          : renderInsightsDetail(groups);
}

function renderInsightsOverview(data: Insights): string {
  const conflicts = data.groups.filter((g) => g.conflict).length;
  const number = (n: number) => n.toLocaleString(dateLocale());
  const stat = (label: string, value: number, note = "") =>
    `<div class="stat"><span class="stat-label">${esc(label)}</span><span class="stat-value">${number(value)}</span><span class="stat-note">${esc(note)}</span></div>`;
  const card = (view: Exclude<InsightsView, "overview">, label: string, value: number, note: string) =>
    `<button class="stat look ${view}" data-insights="open" data-view-name="${view}" ${value ? "" : "disabled"}>
       <span class="stat-label">${esc(label)}</span><span class="stat-value">${number(value)}</span><span class="stat-note">${esc(note)}</span>
     </button>`;
  return `<div class="stats">
      ${stat(t("Fonts"), data.faces)}
      ${stat(t("Active now"), data.activeFaces)}
      ${stat(t("Extra copies"), data.extraCopies, data.extraCopies ? t("about {size}", { size: sizeOf(data.extraBytes) }) : "")}
      ${stat(
        t("Automatic activations"),
        data.auto.events,
        data.auto.events ? tn(data.auto.fonts, "{n} font, last 30 days", "{n} fonts, last 30 days") : t("None in the last 30 days"),
      )}
    </div>
    <h2 class="insights-heading">${t("Needs a look")}</h2>
    <div class="stats">
      ${card("conflicts", t("Conflicts"), conflicts, t("fonts that apps may mix up"))}
      ${card("duplicates", t("Duplicates"), data.groups.length, t("fonts present in several files"))}
      ${card("others", t("Activated by other apps"), data.others.length, t("fonts Typeshelf does not manage"))}
      ${card("merge", t("Families to merge"), data.merges.length, t("that look like parts of one"))}
    </div>
    ${data.groups.length ? "" : `<p class="muted">${t("No duplicates: every font comes from a single file.")}</p>`}
    ${
      documentReports.length
        ? `<h2 class="insights-heading">${t("Documents")}</h2>
           <ul class="document-list">${documentReports
             .map(
               (r) => `<li><button data-insights="document" data-key="${esc(reportKey(r))}">
                 <span>${esc(reportTitle(r))}</span><span class="muted small">${esc(documentSummary(r))}</span></button></li>`,
             )
             .join("")}</ul>`
        : ""
    }`;
}

function renderInsightsDetail(groups: DuplicateGroup[]): string {
  const selected = selectionImpact(state.insights!.groups, state.insightsSelected).files;
  const locations = locationLabels();
  const row = (copy: DuplicateCopy) => {
    const folder = copy.path.slice(0, -fileName(copy.path).length - 1);
    const protectedHint = copy.trashable ? "" : t("Protected system folder: this file cannot be removed here.");
    return `<div class="copy-row" title="${esc(protectedHint)}">
      <input type="checkbox" data-path="${esc(copy.path)}" aria-label="${esc(copy.path)}" ${state.insightsSelected.has(copy.path) ? "checked" : ""} ${copy.trashable ? "" : "disabled"} />
      <span class="copy-dot${copy.active ? " on" : ""}" title="${esc(copy.active ? t("Active now") : t("Not active"))}"></span>
      <span class="copy-file">
        <span class="copy-name">${esc(fileName(copy.path))}</span>
        <button class="link copy-folder" data-insights="reveal" data-file="${esc(copy.path)}" title="${esc(t("Show in the folder"))}">${esc(folder)}</button>
        ${copy.kept ? `<span class="muted small">${t("Kept version")}</span>` : ""}
        ${copy.otherFacesRedundant ? "" : `<span class="copy-warning">${t("Also holds fonts found in no other file")}</span>`}
      </span>
      <span class="copy-meta mono">${copy.version ? `v${versionNumber(copy.version).toFixed(3)}` : "-"}</span>
      <span class="copy-meta">${sizeOf(copy.fileSize)}</span>
      <span class="copy-meta">${dateOf(copy.modified)}</span>
      <span class="chip">${esc(locations[copy.location])}</span>
    </div>`;
  };
  const shown = groups.slice(0, state.insightsLimit);
  return `<div class="insights-bar">
      <button data-insights="back">‹ ${t("Insights")}</button>
      <span class="spacer"></span>
      <button data-insights="select">${t("Select")} ▾</button>
      <button class="danger" data-insights="trash" ${selected ? "" : "disabled"}>${t("Move to Trash")}${selected ? ` (${selected})` : ""}</button>
    </div>
    ${shown
      .map(
        (g) => `<section class="dup-group">
          <h3>${esc(g.family)} <span class="muted">${esc(g.style)}</span>${g.conflict ? ` <span class="chip conflict">${t("Conflict")}</span>` : ""}
            <span class="mono muted small">${esc(g.psName)}</span></h3>
          ${g.copies.map(row).join("")}
        </section>`,
      )
      .join("")}
    ${groups.length ? "" : `<p class="muted">${t("Nothing left to review here.")}</p>`}
    ${groups.length > shown.length ? `<button class="more-button" data-insights="more">${t("Show more")}</button>` : ""}`;
}

/** Fonts that other applications activated, by the application they seem to come from. */
function renderInsightsOthers(data: Insights): string {
  const shown = data.others.slice(0, state.insightsLimit);
  const sources = [...new Set(shown.map((f) => f.source))];
  const rows = (source: string) =>
    shown
      .filter((f) => f.source === source)
      .map((f) => {
        const folder = f.path.slice(0, -fileName(f.path).length - 1);
        return `<div class="copy-row other-row">
          <span class="copy-file">
            <span class="copy-name">${esc(f.family)} <span class="muted">${esc(f.style)}</span></span>
            <button class="link copy-folder" data-insights="reveal" data-file="${esc(f.path)}" title="${esc(t("Show in the folder"))}">${esc(folder)}</button>
          </span>
          <span class="copy-meta mono">${esc(f.psName)}</span>
        </div>`;
      })
      .join("");
  return `<div class="insights-bar">
      <button data-insights="back">‹ ${t("Insights")}</button>
    </div>
    <p class="muted small">${t("These fonts are on for every application, but another one turned them on. Typeshelf leaves them alone; add them to the library to manage them here.")}</p>
    ${sources
      .map((source) => {
        const count = data.others.filter((f) => f.source === source).length;
        return `<section class="dup-group">
          <h3>${esc(source === "Other" ? t("Other") : source)} <span class="muted">${tn(count, "{n} font", "{n} fonts")}</span>
            <button class="link" data-insights="adopt" data-source="${esc(source)}">${t("Add to the library")}</button></h3>
          ${rows(source)}
        </section>`;
      })
      .join("")}
    ${data.others.length ? "" : `<p class="muted">${t("No other application has turned fonts on.")}</p>`}
    ${data.others.length > shown.length ? `<button class="more-button" data-insights="more">${t("Show more")}</button>` : ""}`;
}

/** Families of the library that look like pieces of one, each with the name to give them. */
function renderInsightsMerge(data: Insights): string {
  const shown = data.merges.slice(0, state.insightsLimit);
  return `<div class="insights-bar">
      <button data-insights="back">‹ ${t("Insights")}</button>
    </div>
    <p class="muted small">${t("Merging only changes the family name in the library: the font files are not touched, and favorites, tags and collections stay.")}</p>
    ${shown
      .map(
        (g, i) => `<section class="dup-group">
          <h3>${g.families.map((f) => `${esc(f.name)} <span class="muted">${tn(f.styles, "{n} style", "{n} styles")}</span>`).join(" · ")}</h3>
          <div class="merge-row">
            <input type="text" data-merge-name="${i}" value="${esc(g.suggested)}" aria-label="${esc(t("Family name after the merge"))}" spellcheck="false" />
            <button data-insights="merge" data-index="${i}">${t("Merge")}</button>
          </div>
        </section>`,
      )
      .join("")}
    ${data.merges.length ? "" : `<p class="muted">${t("No families to merge.")}</p>`}
    ${data.merges.length > shown.length ? `<button class="more-button" data-insights="more">${t("Show more")}</button>` : ""}`;
}

async function mergeGroup(index: number) {
  const group = state.insights?.merges[index];
  const into = document.querySelector<HTMLInputElement>(`[data-merge-name="${index}"]`)?.value.trim();
  if (!group || !into || !canEdit()) return;
  const names = group.families.map((f) => f.name);
  await run(api.mergeFamilies(names, into), t("{n} families merged into {name}", { n: names.length, name: into }));
}

/** Adds fonts that other applications activated to the library, where they stay where they are. */
async function adoptOthers(source: string) {
  if (!canEdit()) return;
  const paths = [...new Set((state.insights?.others ?? []).filter((f) => f.source === source).map((f) => f.path))];
  toast(t("Importing…"), false, 60_000);
  const summary = await run(api.importPaths(paths, false));
  if (summary) toast(tn(summary.imported, "{n} style added to the library", "{n} styles added to the library"));
}

function selectMenu(): (MenuItem | "-")[] {
  const apply = (rule: SelectRule) => () => {
    state.insightsSelected = selectByRule(rule, insightsGroups(), state.insights!.groups, state.insightsSelected);
    renderList();
  };
  return [
    { label: t("Inactive copies"), action: apply("inactive") },
    { label: t("Files named like copies"), action: apply("namedCopy") },
    { label: t("Older versions"), action: apply("older") },
    { label: t("Smaller files"), action: apply("smaller") },
    "-",
    {
      label: t("Clear the selection"),
      action: () => {
        state.insightsSelected.clear();
        renderList();
      },
    },
  ];
}

async function trashSelected() {
  const impact = selectionImpact(state.insights!.groups, state.insightsSelected);
  if (!impact.files) return;
  const message = [
    tn(impact.files, "Move {n} file ({size}) to the Trash?", "Move {n} files ({size}) to the Trash?", { size: sizeOf(impact.bytes) }),
    impact.lost ? tn(impact.lost, "Warning: {n} font will have no copy left.", "Warning: {n} fonts will have no copy left.") : "",
    impact.exclusive
      ? tn(impact.exclusive, "Warning: {n} file also holds fonts found nowhere else.", "Warning: {n} files also hold fonts found nowhere else.")
      : "",
  ];
  const ok = await ask(message.filter(Boolean).join("\n\n"), {
    title: t("Move to Trash"),
    kind: "warning",
    okLabel: t("Move to Trash"),
    cancelLabel: t("Cancel"),
  });
  if (!ok) return;
  const paths = [...state.insightsSelected];
  state.insightsSelected.clear();
  await run(api.trashCopies(paths), tn(paths.length, "{n} file moved to the Trash", "{n} files moved to the Trash"));
  loadSystemFonts();
}

function insightsClick(target: HTMLElement) {
  const el = target.closest<HTMLElement>("[data-insights]");
  if (!el) return;
  const action = el.dataset.insights;
  if (action === "select") return menuBelow(el, selectMenu());
  if (action === "trash") return void trashSelected();
  if (action === "merge") return void mergeGroup(Number(el.dataset.index));
  if (action === "adopt") return void adoptOthers(el.dataset.source!);
  if (action === "reveal") return void revealItemInDir(el.dataset.file!).catch((e) => toast(String(e), true));
  if (action === "document") {
    const report = documentReports.find((r) => reportKey(r) === el.dataset.key);
    if (report) showDocumentCard(report);
    return;
  }
  if (action === "retry") {
    state.insightsError = null;
    loadInsights(true);
  } else if (action === "more") state.insightsLimit += INSIGHTS_PAGE;
  else if (action === "back" || action === "open") {
    state.insightsView = action === "back" ? "overview" : (el.dataset.viewName as InsightsView);
    state.insightsSelected.clear();
    state.insightsLimit = INSIGHTS_PAGE;
    $("#family-list").scrollTop = 0;
  }
  renderList();
}

function statusControl(fam: Family, act = activation(fam)) {
  if (act === "missing") return `<span class="lock" title="${esc(missingLabel(fam))}">${icon("inactive", 13)}</span>`;
  return act === "system"
    ? `<span class="lock" title="${esc(activationLabels().system)}">${icon("lock", 13)}</span>`
    : `<button class="switch${act !== "inactive" ? " on" : ""} ${act}" data-action="toggle" role="switch" aria-checked="${act !== "inactive"}" title="${esc(activationLabels()[act])}"><span></span></button>`;
}

function starButton(fam: Family) {
  return `<button class="star${fam.starred ? " on" : ""}" data-action="star" title="${esc(fam.starred ? t("Remove from favorites") : t("Add to favorites"))}">${fam.starred ? "★" : "☆"}</button>`;
}

function renderCard(fam: Family): string {
  const act = activation(fam);
  return `<div class="font-card${isSelected(fam.key) ? " selected" : ""}${act === "missing" ? " missing" : ""}" data-family="${esc(fam.key)}" draggable="true">
    <div class="card-head">
      <span class="dot ${act}" title="${esc(act === "missing" ? missingLabel(fam) : activationLabels()[act])}"></span>
      <span class="card-name">${esc(fam.name)}</span>
      <span class="card-meta">· ${tn(fam.faces.length, "{n} style", "{n} styles")}</span>
      ${state.sidebar === "used" && fam.used ? `<span class="card-meta">· ${esc(usedLabel(fam))}</span>` : ""}
      ${fam.variable ? `<span class="pill">VAR</span>` : ""}
      ${currentPill(fam)}
      ${chips(fam)}
      <span class="card-actions">${starButton(fam)}${statusControl(fam, act)}</span>
    </div>
    ${cardPreview(fam)}
  </div>`;
}

interface ColumnDef {
  label: string;
  /** Marks of the cell, for a family and for one of its styles (markup, already escaped). */
  family: (fam: Family) => string;
  face: (face: Face) => string;
  sort?: Sort;
}

const columnDefs = (): Record<ColumnId, ColumnDef> => {
  const text = (value: string | null | undefined) => esc(value || "-");
  const weights = (fam: Family) => {
    const all = fam.faces.map((f) => f.weight);
    const [low, high] = [Math.min(...all), Math.max(...all)];
    return low === high ? String(low) : `${low}–${high}`;
  };
  return {
    star: { label: "★", family: starButton, face: () => "" },
    format: { label: t("Format"), family: (fam) => formatOf(fam.rep.path), face: (f) => formatOf(f.path), sort: "format" },
    added: { label: t("Added"), family: (fam) => dateOf(fam.addedAt), face: (f) => dateOf(f.addedAt), sort: "recent" },
    styles: { label: t("Styles"), family: (fam) => String(fam.faces.length), face: () => "", sort: "styles" },
    class: { label: t("Class"), family: (fam) => text(classLabels()[fam.classification]), face: (f) => text(classLabels()[f.classification]), sort: "class" },
    weight: { label: t("Weight"), family: weights, face: (f) => String(f.weight) },
    designer: { label: t("Designer"), family: (fam) => text(fam.rep.designer), face: (f) => text(f.designer), sort: "designer" },
    foundry: { label: t("Foundry"), family: (fam) => text(fam.rep.manufacturer), face: (f) => text(f.manufacturer), sort: "foundry" },
    version: { label: t("Version"), family: (fam) => text(fam.rep.version), face: (f) => text(f.version), sort: "version" },
    glyphs: { label: t("Glyphs"), family: (fam) => String(fam.rep.glyphCount), face: (f) => String(f.glyphCount), sort: "glyphs" },
    variable: { label: t("Variable"), family: (fam) => (fam.variable ? t("Variable") : ""), face: (f) => (f.variable ? t("Variable") : "") },
    tags: { label: t("Tags"), family: (fam) => chips(fam), face: () => "" },
    used: { label: t("Last used"), family: (fam) => esc(usedLabel(fam)), face: () => "", sort: "used" },
  };
};

/** The cell of a column: centred, free-form markup (tags), or muted text. */
const cell = (id: ColumnId, html: string) => `<span class="${COLUMNS[id].center ? "t-center" : id === "tags" ? "t-cell" : "muted"}">${html}</span>`;

function tableHead(): string {
  const arrow = (sort: Sort, desc?: Sort) => (state.sort === sort ? " ↑" : desc && state.sort === desc ? " ↓" : "");
  const defs = columnDefs();
  const columns = settings.listColumns
    .map((id) => {
      const { label, sort } = defs[id];
      const inner = sort ? `<button type="button" data-sort="${sort}">${esc(label)}${arrow(sort)}</button>` : esc(label);
      return `<span class="t-col${COLUMNS[id].center ? " t-center" : ""}" data-col="${id}" draggable="true" title="${esc(t("Drag to move the column"))}">${inner}</span>`;
    })
    .join("");
  return `<div class="t-head">
    <span></span><span></span>
    <span>${t("Preview")}</span>
    <button type="button" data-sort="name">${t("Name")}${arrow("name", "name-desc")}</button>
    ${columns}
    <span class="t-center"><button type="button" class="t-columns" data-action="columns" title="${esc(t("Choose the columns"))}" aria-label="${esc(t("Choose the columns"))}">${icon("more", 14)}</button></span>
  </div>`;
}

function renderRow(fam: Family): string {
  const defs = columnDefs();
  const act = activation(fam);
  const open = state.expanded.has(fam.key);
  const many = fam.faces.length > 1;
  return `<div class="t-row${isSelected(fam.key) ? " selected" : ""}${act === "missing" ? " missing" : ""}" data-family="${esc(fam.key)}" draggable="true">
      <span>${many ? `<button class="chevron${open ? " open" : ""}" data-action="expand" aria-label="${esc(t("Show the styles"))}">${icon("chevron", 14)}</button>` : ""}</span>
      <span class="dot ${act}" title="${esc(activationLabels()[act])}"></span>
      <span class="t-preview" ${previewAttrs(cardFace(fam))}>${markMissing(previewTextOf(fam.name), cardFace(fam))}</span>
      <span class="t-name">${esc(fam.name)}${many ? ` <span class="muted">(${fam.faces.length})</span>` : ""} ${currentPill(fam)} ${chips(fam)}${state.sidebar === "used" && fam.used ? ` <span class="muted small">${esc(usedLabel(fam))}</span>` : ""}</span>
      ${settings.listColumns.map((id) => cell(id, defs[id].family(fam))).join("")}
      <span class="t-center">${statusControl(fam, act)}</span>
    </div>`;
}

function renderFaceRow(fam: Family, f: Face): string {
  const defs = columnDefs();
  return `<div class="t-row t-face" data-family="${esc(fam.key)}" data-face="${esc(f.id)}">
        <span></span><span></span>
        <span class="t-preview" ${previewAttrs(f)}>${markMissing(previewTextOf(f.fullName), f)}</span>
        <span class="t-name">${esc(f.style)} <span class="muted">· ${f.weight}${f.italic ? ` · ${t("italic")}` : ""}</span></span>
        ${settings.listColumns.map((id) => cell(id, defs[id].face(f))).join("")}
        <span></span>
      </div>`;
}

function chips(fam: Family): string {
  const tags = tagsOf(fam);
  const shown = tags.slice(0, 2).map(tagChip).join("");
  return shown + (tags.length > 2 ? `<span class="muted small">+${tags.length - 2}</span>` : "");
}

/** The wrap button: the list keeps one line per card in the table and in "Preview in your design". */
function applyWrap() {
  const blocked = designActive() || settings.view === "rows";
  $("#family-list").classList.toggle("wrap", settings.previewWrap && !blocked);
  const button = $<HTMLButtonElement>("#wrap-button");
  button.disabled = blocked;
  button.classList.toggle("on", settings.previewWrap);
  button.setAttribute("aria-pressed", String(settings.previewWrap));
}

function setPreviewText(text: string) {
  state.previewText = text;
  settings.previewText = text;
  $<HTMLInputElement>("#preview-text").value = text;
  refreshPreviews();
}

function setPreviewSize(size: number) {
  state.previewSize = Math.min(PREVIEW_MAX, Math.max(PREVIEW_MIN, Math.round(size)));
  settings.previewSize = state.previewSize;
  refreshPreviews();
}

/** Cheap update used while typing in the preview field or moving the slider. */
function refreshPreviews() {
  const list = $("#family-list");
  list.style.setProperty("--preview-size", `${state.previewSize}px`);
  if (state.compare) renderCompare();
  if (familyList.active) familyList.redraw();
  else
    list.querySelectorAll<HTMLElement>("[data-gfamily] .preview, [data-gfamily] .t-preview").forEach((el) => {
      el.textContent = state.previewText || el.closest<HTMLElement>("[data-gfamily]")!.dataset.gfamily!;
    });
  $<HTMLInputElement>("#preview-size").value = String(state.previewSize);
  const field = $<HTMLInputElement>("#preview-size-value");
  // Not while someone types in it: "1" on the way to "120" must not become 8.
  if (document.activeElement !== field) field.value = String(state.previewSize);
  if (state.selected?.startsWith("g:") || state.tab === "styles" || state.tab === "features" || state.tab === "axes") renderDetail();
}

// ------------------------------------------------------------------ comparing styles

function faceById(id: string): { face: Face; family: Family } | null {
  for (const family of state.families) {
    const face = family.faces.find((f) => f.id === id);
    if (face) return { face, family };
  }
  return null;
}

function openCompare(families: Family[]) {
  if (families.length < 2) return;
  const chosen = families.slice(0, COMPARE_MAX);
  if (families.length > chosen.length) toast(t("Only the first {n} families are compared.", { n: COMPARE_MAX }));
  state.compare = {
    items: chosen.map((fam) => ({ family: fam.key, face: (fam.key === state.selected ? currentFace(fam) : fam.rep).id })),
    mode: state.compare?.mode ?? "side",
  };
  render();
  void loadCompareMetrics();
}

function closeCompare() {
  state.compare = null;
  render();
}

/** The measures come with the details of a style: read the files of those not read yet. */
async function loadCompareMetrics() {
  const missing = (state.compare?.items ?? []).flatMap((item) => {
    const face = faceById(item.face)?.face;
    return face?.available && !state.details.has(face.id) ? [face] : [];
  });
  if (!missing.length) return;
  await Promise.all(
    missing.map(async (face) => {
      try {
        state.details.set(face.id, await api.faceDetails(fileId(face)));
      } catch {
        /* the guides of this style are left out */
      }
    }),
  );
  if (state.compare) renderCompare();
}

function renderCompare() {
  const compare = state.compare!;
  $("#filter-bar").hidden = true;
  const rows = compare.items.flatMap((item, i) => {
    const found = faceById(item.face);
    return found ? [{ i, ...found }] : [];
  });
  $("#list-title").textContent = t("Compare");
  $("#list-subtitle").textContent = tn(rows.length, "{n} style", "{n} styles");
  const compared: Compared[] = rows.map(({ i, face }) => ({
    css: cssFont(face),
    metrics: state.details.get(face.id)?.metrics ?? null,
    color: COMPARE_COLORS[i],
  }));
  const pictures = compareSvgs(compared, state.previewText || "Hamburgefonstiv", Math.max(48, state.previewSize), compare.mode);
  const legend = ({ i, face, family }: (typeof rows)[number]) => `<div class="compare-legend">
      <span class="compare-dot" style="background:${COMPARE_COLORS[i]}"></span><strong>${esc(family.name)}</strong>
      ${
        family.faces.length > 1
          ? `<select data-compare-face="${i}" aria-label="${esc(t("Style"))}">${family.faces
              .map((f) => `<option value="${esc(f.id)}"${f.id === face.id ? " selected" : ""}>${esc(f.style)}</option>`)
              .join("")}</select>`
          : `<span class="muted">${esc(face.style)}</span>`
      }
    </div>`;
  const mode = (name: CompareMode, label: string) => `<button type="button" data-compare-mode="${name}" class="${compare.mode === name ? "on" : ""}">${label}</button>`;
  $("#family-list").innerHTML = `
    <div class="compare-bar">
      <div class="segmented">${mode("side", t("Side by side"))}${mode("overlay", t("Overlaid"))}</div>
      <span class="spacer"></span>
      <button type="button" data-compare="close">${t("Close the comparison")}</button>
    </div>
    ${
      compare.mode === "overlay"
        ? `<div class="compare-legends">${rows.map(legend).join("")}</div><div class="compare-stage">${pictures[0]}</div>`
        : rows.map((row, k) => `<section class="compare-item">${legend(row)}<div class="compare-stage">${pictures[k]}</div></section>`).join("")
    }
    ${metricsTable(rows.map(({ i, face, family }) => ({ name: `${family.name} ${face.style}`, color: COMPARE_COLORS[i], metrics: state.details.get(face.id)?.metrics ?? null })))}`;
}

function compareClick(target: HTMLElement) {
  const mode = target.closest<HTMLElement>("[data-compare-mode]")?.dataset.compareMode;
  if (mode && state.compare) {
    state.compare.mode = mode === "overlay" ? "overlay" : "side";
    return renderCompare();
  }
  if (target.closest('[data-compare="close"]')) closeCompare();
}

function compareChange(target: HTMLElement) {
  const select = target.closest<HTMLSelectElement>("[data-compare-face]");
  if (!select || !state.compare) return;
  state.compare.items[+select.dataset.compareFace!].face = select.value;
  renderCompare();
  void loadCompareMetrics();
}

// ------------------------------------------------------------------ design applications

const designActive = () => !!state.design && !isGoogle() && !isInsights() && !isIcons() && !state.compare;

/** The face of the font used in the document and the card colour, read once per rendering. */
let designContext: { reference: Face | null; card: string } = { reference: null, card: "" };

function updateDesignContext() {
  if (!state.design) return;
  const font = state.design.selection.font;
  designContext = {
    reference: findFace(font),
    card: getComputedStyle(document.documentElement).getPropertyValue("--card").trim(),
  };
}

function findFace(psName: string | null): Face | null {
  for (const fam of state.families) {
    const face = fam.faces.find((f) => f.psName === psName);
    if (face) return face;
  }
  return null;
}

/** The style a family is applied with: the one picked, else the closest to the document's. */
function matchingFace(fam: Family): Face {
  const picked = fam.key === state.selected ? fam.faces.find((f) => f.id === state.faceId) : undefined;
  if (picked) return picked;
  return designActive() && designContext.reference ? closestFace(fam.faces, designContext.reference) : fam.rep;
}

/** The face on a family's card: while previewing a design, the one that would be applied. */
const cardFace = (fam: Family) => (designActive() ? matchingFace(fam) : fam.rep);

const previewTextOf = (fallback: string) => (designActive() ? oneLine(state.design!.selection.text) : state.previewText || fallback);

/**
 * Styles of "Preview in your design". Created here, not written in index.html: Tauri adds the
 * hash of a style element of the page to the CSP, which then refuses every style attribute.
 */
const designSheet = document.head.appendChild(document.createElement("style"));

const designFrameMode = () => frameMode(state.design!.selection, stored("designFrame", "artboard"));

/** The preview of a card, which keeps the lines of the selected text. */
function cardPreview(fam: Family): string {
  const attrs = previewAttrs(cardFace(fam));
  if (!designActive()) return `<div class="preview" ${attrs}>${markMissing(state.previewText || fam.name, cardFace(fam))}</div>`;
  const { selection } = state.design!;
  const lines = designLines(selection.text);
  if (designFrameMode() !== "text") {
    const run = `<span class="design-run">${esc(lines.join("\n"))}</span>`;
    return `<div class="preview" ${attrs}><div class="design-stage"><div class="design-art"></div><div class="design-box">${run}</div></div></div>`;
  }
  const text = esc(lines.slice(0, MAX_LINES).join("\n"));
  return `<div class="preview${lines.length > MAX_LINES ? " more" : ""}" ${attrs}><span class="design-run">${text}</span></div>`;
}

/** What each face cannot draw of a preview text, by "file id|text". Asked once the rows are on screen. */
const missingChars = new Map<string, Set<number>>();
const askingMissing = new Set<string>();
const MISSING_CACHE = 4000;
const MISSING_BATCH = 120;
const MISSING_TEXT = 200;
let missingTimer = 0;

/** The text of a preview, with the characters the face has no glyph for marked. */
function markMissing(text: string, face: Face): string {
  const gone = designActive() ? undefined : missingChars.get(`${fileId(face)}|${text}`);
  if (!gone?.size) return esc(text);
  const title = esc(t("This style has no glyph for this character"));
  return [...text].map((c) => (gone.has(c.codePointAt(0)!) ? `<span class="missing" title="${title}">${esc(c)}</span>` : esc(c))).join("");
}

function scheduleMissing() {
  clearTimeout(missingTimer);
  missingTimer = window.setTimeout(() => void syncMissing(), 150);
}

/** Asks for the missing characters of the previews on screen, then marks them in place. */
async function syncMissing() {
  if (designActive() || !familyList.active || familyList.moving) return;
  const wanted = new Map<string, [string, string]>();
  $("#family-list")
    .querySelectorAll<HTMLElement>("[data-pf]")
    .forEach((el) => {
      const text = el.textContent ?? "";
      const key = `${el.dataset.pf}|${text}`;
      if (text && text.length <= MISSING_TEXT && !missingChars.has(key) && !askingMissing.has(key)) wanted.set(key, [el.dataset.pf!, text]);
    });
  const batch = [...wanted].slice(0, MISSING_BATCH);
  if (!batch.length) return;
  for (const [key] of batch) askingMissing.add(key);
  let found: number[][] = [];
  try {
    found = await api.missingCharacters(batch.map(([, request]) => request));
  } catch {
    // The previews just show no mark.
  }
  if (missingChars.size > MISSING_CACHE) missingChars.clear();
  batch.forEach(([key], i) => {
    askingMissing.delete(key);
    missingChars.set(key, new Set(found[i] ?? []));
  });
  paintMissing();
  if (wanted.size > batch.length) scheduleMissing();
}

/** Marks the characters in the previews already on screen. */
function paintMissing() {
  $("#family-list")
    .querySelectorAll<HTMLElement>("[data-pf]")
    .forEach((el) => {
      if (el.dataset.hover || el.querySelector(".missing")) return;
      const text = el.textContent ?? "";
      if (missingChars.get(`${el.dataset.pf}|${text}`)?.size) el.innerHTML = markMissing(text, { id: el.dataset.pf!, previewId: el.dataset.pf } as Face);
    });
}

/** Attributes of a preview in the list. While it scrolls, a font not declared yet waits: loading
 * it on the way would stall the scroll. */
function previewAttrs(face: Face): string {
  const waits = familyList.moving && !isDeclared(state.lib?.id ?? "", fileId(face));
  return `data-pf="${esc(fileId(face))}" ${waits ? `data-font="${esc(fileId(face))}" ` : ""}style="font-family:${waits ? "sans-serif" : cssFont(face)}"`;
}

function currentPill(fam: Family): string {
  const font = designActive() ? state.design!.selection.font : null;
  return font && fam.faces.some((f) => f.psName === font) ? `<span class="pill current">${esc(t("Current"))}</span>` : "";
}

/** The cards follow the style picked for the selected family. */
function refreshDesignFaces() {
  $("#family-list")
    .querySelectorAll<HTMLElement>(".font-card, .t-row:not(.t-face)")
    .forEach((row) => {
      const fam = familyByKey(row.dataset.family!);
      const preview = row.querySelector<HTMLElement>(".preview, .t-preview");
      if (!fam || !preview) return;
      preview.style.fontFamily = cssFont(cardFace(fam));
      delete preview.dataset.font;
    });
}

function renderDesignBar() {
  const bar = $("#design-bar");
  const active = designActive();
  bar.hidden = !active;
  $<HTMLInputElement>("#preview-text").disabled = active;
  $<HTMLButtonElement>("#preview-texts-button").disabled = active;
  applyWrap();
  if (!active) {
    designSheet.textContent = "";
    return;
  }
  updateDesignContext();
  const { client, selection } = state.design!;
  const mode = designFrameMode();
  const backdrop = selection.backdrop ? backdropURL(selection.backdrop.id) : null;
  designSheet.textContent = designCSS(selection, designContext.card, mode, backdrop);
  const frameLabels: Record<FrameMode, string> = { artboard: t("Artboard"), area: t("Area"), text: t("Text only") };
  const frames = frameModes(selection)
    .map((m) => `<button type="button" data-design="${m}" aria-pressed="${m === mode}"${m === mode ? ` class="on"` : ""}>${esc(frameLabels[m])}</button>`)
    .join("");
  const approximations: Record<DesignSelection["approximate"][number], string> = {
    warp: t("warped text"),
    effects: t("layer effects"),
    path: t("text on a path"),
    mixed: t("mixed styles"),
  };
  const approximate = selection.approximate.map((a) => approximations[a]).join(", ");
  const used = designContext.reference?.fullName ?? selection.font;
  const style = [used, selection.size && Math.round(selection.size * 10) / 10].filter(Boolean).join(" · ");
  const applicable = !!familyByKey(state.selected)?.paths.length;
  bar.innerHTML = `
    <strong>${esc(t("Preview from {app}", { app: client }))}</strong>
    <span class="design-text">“${esc(oneLine(selection.text))}”</span>
    <span class="muted">${esc(style)}</span>
    ${approximate ? `<span class="muted">${esc(t("Approximate: {what}", { what: approximate }))}</span>` : ""}
    ${frames ? `<span class="segmented">${frames}</span>` : ""}
    <button type="button" data-design="refresh">${esc(t("Refresh"))}</button>
    <button type="button" class="primary" data-design="apply"${applicable ? "" : " disabled"}>${esc(t("Apply"))}</button>
    <button type="button" data-design="close">${esc(t("Close"))}</button>`;
}

function closeDesign() {
  state.design = null;
  renderList();
}

function openDesign(client: string, selection: DesignSelection) {
  state.design = { client, selection };
  if (isGoogle() || isInsights()) {
    state.sidebar = "all";
    state.selected = null;
  }
  const scroll = $("#family-list").scrollTop;
  render();
  $("#family-list").scrollTop = scroll;
}

/** "Apply in …" for each application able to take a font. */
async function applyItems(fam: Family, face?: Face): Promise<MenuItem[]> {
  if (!fam.paths.length) return [];
  const apps = await api.bridgeApps().catch(() => []);
  const chosen = face ?? matchingFace(fam);
  return apps
    .filter((a) => a.can.includes("apply"))
    .map((a) => ({
      label:
        fam.faces.length > 1 ? t("Apply {style} in {app}", { style: chosen.style, app: a.name }) : t("Apply in {app}", { app: a.name }),
      action: () => applyFont(a.name, chosen),
    }));
}

/** The applications whose plugin answers and can send their selected text. */
let designApps: ConnectedApp[] = [];
/** What the button shows, to leave it alone while nothing changes. */
let designShown = "";

const appTitle = (app: ConnectedApp) => (app.document ? `${app.name} · ${app.document}` : app.name);
/** The badge of the settings list: plugins name themselves "After Effects", ids are "after-effects". */
const appBadge = (app: ConnectedApp) => pluginBadge(app.name.toLowerCase().replace(/ /g, "-"));

async function refreshDesignApps() {
  designApps = (await api.bridgeApps().catch(() => [])).filter((a) => a.can.includes("selection"));
  renderDesignButton();
}

function renderDesignButton() {
  const [first, ...others] = designApps;
  // Named even with no application, greyed: this is how the button is found.
  const label = !first ? t("Preview in design") : others.length ? `${t("Preview in design")} ▾` : t("Preview in {app}", { app: first.name });
  const title = first ? [t("Preview the selected text of"), ...designApps.map(appTitle)].join("\n") : t("Preview in your design");
  const badges = designApps.map(appBadge).join("");
  const shown = JSON.stringify([label, title, badges]);
  if (shown === designShown) return;
  designShown = shown;
  const button = $("#design-button");
  button.classList.toggle("live", !!first);
  button.title = title;
  button.setAttribute("aria-label", label);
  const slot = button.querySelector<HTMLElement>(".design-badges")!;
  slot.innerHTML = badges;
  slot.hidden = !badges;
  // The badges stand for the icon; without any (an application with none) the icon stays.
  button.classList.toggle("badged", !!badges);
  button.querySelector(".design-label")!.textContent = label;
}

/** The entries that open the card of the documents reported lately. */
function documentMenu(): MenuItem[] {
  if (!documentReports.length) return [];
  return [
    { label: t("Fonts of the document"), header: true },
    ...documentReports.slice(0, 5).map((r) => ({
      label: reportTitle(r),
      icon: pluginBadge(r.client.toLowerCase().replace(/ /g, "-")),
      action: () => showDocumentCard(r),
    })),
  ];
}

/** One application: its text is asked at once. Otherwise a menu picks one, or says what to open. */
async function onDesignButton(button: HTMLElement) {
  await refreshDesignApps();
  if (designApps.length === 1) {
    hideMenu();
    return requestSelection(designApps[0].name);
  }
  menuBelow(
    button,
    designApps.length
      ? [
          { label: t("Preview the selected text of"), header: true },
          ...designApps.map((a) => ({ label: appTitle(a), icon: appBadge(a), action: () => requestSelection(a.name) })),
          ...documentMenu(),
        ]
      : [
          { label: t("Open a design app with the Typeshelf plugin"), header: true },
          { label: t("In Adobe apps, open the Typeshelf panel"), header: true },
          ...documentMenu(),
          {
            label: t("Plugin settings…"),
            action: () => {
              $("#settings-button").click();
              $('[data-settings-tab="plugins"]').click();
            },
          },
        ],
  );
}

/** Commands sent and not yet answered, with the timer that gives up on them. */
const awaiting = new Map<number, number>();
/** Answers that arrived before the call sending their command returned. */
const answered = new Set<number>();
/** Selections asked again after applying: ignored if the preview was closed meanwhile. */
const refreshes = new Set<number>();

function awaitReply(id: number, client: string) {
  if (answered.delete(id)) return;
  awaiting.set(
    id,
    window.setTimeout(() => {
      awaiting.delete(id);
      toast(t("{app} did not answer", { app: client }), true);
    }, 12_000),
  );
}

const bridgeFailure = (client: string, error: unknown) =>
  toast(String(error) === `${client} is not connected` ? t("{app} is not connected", { app: client }) : String(error), true);

/** The style being dragged out of the list, by PostScript name. */
let draggedFont: string | null = null;

async function dropOnCanvas(psName: string) {
  try {
    const dropped = await api.bridgeDrop(psName);
    if (!dropped) return;
    awaitReply(dropped.id, dropped.client);
    // Applying may have activated the font.
    reload();
  } catch (e) {
    const known = String(e).match(/^Open the Typeshelf panel in (.+) to apply fonts to it$/);
    toast(known ? t("Open the Typeshelf panel in {app} to apply fonts to it", { app: known[1] }) : String(e), true);
  }
}

async function applyFont(client: string, face: Face) {
  try {
    awaitReply(await api.bridgeApply(client, face.psName), client);
  } catch (e) {
    return bridgeFailure(client, e);
  }
  // Applying may have activated the font.
  reload();
}

function applyToDesign(key: string, faceId?: string) {
  const fam = familyByKey(key);
  if (!state.design || !fam?.paths.length) return;
  applyFont(state.design.client, fam.faces.find((f) => f.id === faceId) ?? matchingFace(fam));
}

async function requestSelection(client: string, refresh = false) {
  try {
    const id = await api.bridgeRequestSelection(client);
    if (refresh) refreshes.add(id);
    awaitReply(id, client);
  } catch (e) {
    bridgeFailure(client, e);
  }
}

function onBridgeResult(result: BridgeResult) {
  const { client, id } = result;
  if (id !== null) {
    if (awaiting.has(id)) {
      clearTimeout(awaiting.get(id));
      awaiting.delete(id);
    } else answered.add(id);
    if (refreshes.delete(id) && state.design?.client !== client) return;
  }
  const reasons: Record<string, string> = {
    no_document: t("No document is open"),
    no_selection: t("Select some text first"),
    font_unavailable: t("The application does not see this font yet. Try again."),
    font_refused: t("The application did not apply this font: it may lack these letters"),
  };
  if (!result.ok) return toast(`${client} : ${reasons[result.error ?? ""] ?? result.error}`, true);
  if (result.kind === "apply") loadUsage().then(() => (rebuild(), render()));
  if (result.kind === "selection") {
    return result.selection ? openDesign(client, result.selection) : toast(`${client} : ${reasons.no_selection}`, true);
  }
  toast(tn(result.count, "Applied in {app} ({n} text object)", "Applied in {app} ({n} text objects)", { app: client }));
  // The document changed: show its new font as the current one.
  if (state.design?.client === client) requestSelection(client, true);
}

// ------------------------------------------------------------------ rendering: detail

function currentFace(fam: Family): Face {
  // In "Preview in your design", the details show the style the card shows.
  return fam.faces.find((f) => f.id === state.faceId) ?? cardFace(fam);
}

/** What was typed in a note, until the library holds it. */
let noteDraft: { library: string; family: string; text: string } | null = null;
let noteTimer: number | undefined;

const noteOf = (family: string) =>
  noteDraft && noteDraft.family === family && noteDraft.library === state.lib?.id ? noteDraft.text : (state.lib?.notes[family] ?? "");

/** Saves without a reload: the pane must not be redrawn under someone typing. */
async function saveNote() {
  clearTimeout(noteTimer);
  const draft = noteDraft;
  // Never into another library than the one it was typed in.
  if (!draft || draft.library !== state.lib?.id) return;
  try {
    await api.setNote(draft.family, draft.text);
  } catch (e) {
    toast(String(e), true);
    return;
  }
  if (noteDraft === draft) noteDraft = null;
  if (state.lib?.id !== draft.library) return;
  const note = draft.text.trim();
  if (note) state.lib.notes[draft.family] = note;
  else delete state.lib.notes[draft.family];
  const fam = familyByKey(draft.family);
  if (fam) {
    fam.search = familySearch(fam.name, fam.faces);
    fam.fields = searchFields(fam.faces, state.lib?.notes[fam.name]);
  }
  counts.clear();
}

function noteField(family: string): string {
  const note = noteOf(family);
  const readOnly = !!state.lib?.readOnly;
  if (readOnly && !note) return "";
  return `<textarea id="note" class="note" data-family="${esc(family)}" rows="2" maxlength="10000" aria-label="${esc(t("Note"))}" placeholder="${esc(t("Add a note…"))}"${readOnly ? " readonly" : ""}>${esc(note)}</textarea>`;
}

const scopeButton = (scope: Scope, label: string, on: boolean) =>
  `<button data-scope="${scope}" class="${on ? "on" : ""}">${label}</button>`;

/** The panel while several families are selected: what they have in common, and the actions on all of them. */
function renderGroupDetail(pane: HTMLElement, families: Family[]) {
  pane.classList.remove("missing");
  const acts = new Set(families.map(activation));
  const act: Activation = acts.size === 1 ? [...acts][0] : "mixed";
  const starred = families.every((f) => f.starred);
  const styles = families.reduce((n, f) => n + f.faces.length, 0);
  const changeable = families.some((f) => !f.system && f.paths.length);
  pane.innerHTML = `
    <header class="detail-head">
      <div class="detail-top" data-tauri-drag-region>
        <div class="detail-name">
          <strong>${tn(families.length, "{n} family selected", "{n} families selected")}</strong>
          <span class="muted">${tn(styles, "{n} style", "{n} styles")}</span>
        </div>
        <button class="tool" data-action="more" title="${esc(t("More actions"))}" aria-label="${esc(t("More actions"))}">${icon("more")}</button>
        <button class="tool" data-action="close" title="${esc(t("Close the details"))}" aria-label="${esc(t("Close the details"))}">${icon("close")}</button>
      </div>
      <div class="status-line">
        ${
          changeable
            ? `<div class="segmented" title="${esc(activationLabels()[act])}">
                ${scopeButton("none", t("Off"), act === "inactive")}
                ${scopeButton("temporary", t("Session"), act === "temporary")}
                ${scopeButton("persistent", t("On"), act === "persistent")}
              </div>`
            : `<span class="dot ${act}"></span><span>${esc(activationLabels()[act])}</span>`
        }
        <span class="spacer"></span>
        <button class="star${starred ? " on" : ""}" data-action="star" title="${esc(starred ? t("Remove from favorites") : t("Add to favorites"))}">${starred ? "★" : "☆"}</button>
      </div>
      <div class="detail-tags"><button class="chip-add" data-action="tags">＋ ${t("Tag")}</button></div>
      <button type="button" class="primary group-compare" data-action="compare">${t("Compare")}</button>
    </header>
    <div class="detail-body group-list">${families
      .map(
        (f) => `<div class="group-item"><span class="group-name" style="font-family:${cssFont(f.rep)}">${esc(f.name)}</span><span class="muted">${tn(f.faces.length, "{n} style", "{n} styles")}</span></div>`,
      )
      .join("")}</div>`;
}

function renderDetail() {
  const pane = $("#detail");
  pane.classList.remove("missing");
  $("#inspector-button").classList.toggle("on", settings.inspector);
  if (isInsights() || isIcons() || state.compare) {
    pane.hidden = true;
    pane.innerHTML = "";
    return;
  }
  if (state.selected?.startsWith("g:")) {
    const g = googleByName(state.selected.slice(2));
    pane.hidden = !g || !settings.inspector;
    if (g && !pane.hidden) renderGoogleDetail(pane, g);
    else pane.innerHTML = "";
    return;
  }
  const fam = familyByKey(state.selected);
  pane.hidden = !fam || !settings.inspector;
  if (!fam || pane.hidden) {
    pane.innerHTML = "";
    return;
  }
  const group = pickedFamilies();
  if (group.length > 1) return renderGroupDetail(pane, group);
  if (state.tab === "axes" && !fam.variable) state.tab = "specimen";
  const face = currentFace(fam);
  const act = activation(fam);
  pane.classList.toggle("missing", act === "missing");
  const needsFile = state.tab !== "specimen" && state.tab !== "styles";
  const tabs: [Tab, string][] = [
    ["specimen", t("Specimen")],
    ["styles", t("Styles")],
    ["glyphs", t("Glyphs")],
    ["languages", t("Languages")],
    ["features", "OpenType"],
  ];
  if (fam.variable) tabs.push(["axes", t("Variable")]);
  tabs.push(["info", t("Info")]);

  // A redraw while someone types a note keeps the field, with its caret.
  const typed = pane.querySelector<HTMLTextAreaElement>("#note");
  const typing = typed && typed === document.activeElement && typed.dataset.family === fam.name ? typed : null;

  pane.innerHTML = `
    <header class="detail-head">
      <div class="detail-top" data-tauri-drag-region>
        <div class="detail-name">
          <strong>${esc(fam.name)}</strong>
          ${
            fam.faces.length > 1
              ? `<select id="face-select" title="${esc(t("Displayed style"))}">${fam.faces
                  .map((f) => `<option value="${esc(f.id)}"${f.id === face.id ? " selected" : ""}>${esc(f.style)}</option>`)
                  .join("")}</select>`
              : `<span class="muted">${esc(face.style)}</span>`
          }
        </div>
        <button class="tool" data-action="more" title="${esc(t("More actions"))}" aria-label="${esc(t("More actions"))}">${icon("more")}</button>
        <button class="tool" data-action="close" title="${esc(t("Close the details"))}" aria-label="${esc(t("Close the details"))}">${icon("close")}</button>
      </div>
      <div class="hero" style="font-family:${cssFont(face)}">Aa</div>
      <div class="status-line">
        ${
          act === "system" || act === "missing"
            ? `<span class="dot ${act}"></span><span>${esc(act === "missing" ? missingLabel(fam) : fam.adobe ? t("Synchronised by Adobe Creative Cloud") : activationLabels().system)}</span>${fam.adobe ? `<button type="button" data-action="adobe-web">${t("Open on fonts.adobe.com")}</button>` : ""}`
            : `<div class="segmented" title="${esc(activationLabels()[act])}">
                ${scopeButton("none", t("Off"), act === "inactive")}
                ${scopeButton("temporary", t("Session"), act === "temporary")}
                ${scopeButton("persistent", t("On"), act === "persistent")}
              </div>`
        }
        <span class="spacer"></span>
        <button class="star${fam.starred ? " on" : ""}" data-action="star" title="${esc(fam.starred ? t("Remove from favorites") : t("Add to favorites"))}">${fam.starred ? "★" : "☆"}</button>
      </div>
      <div class="detail-tags">
        ${tagsOf(fam).map(tagChip).join("")}
        <button class="chip-add" data-action="tags">＋ ${t("Tag")}</button>
      </div>
      ${noteField(fam.name)}
      <nav class="tabs">
        ${tabs.map(([t, l]) => `<button data-tab="${t}" class="${state.tab === t ? "on" : ""}">${l}</button>`).join("")}
      </nav>
    </header>
    <div class="detail-body">${
      !face.available && needsFile
        ? emptyNote("Aa", activationLabels().missing, t("The font file is needed to show this."))
        : renderTab(fam, face)
    }</div>`;

  const field = pane.querySelector<HTMLTextAreaElement>("#note");
  if (typing && field) {
    field.replaceWith(typing);
    typing.focus();
  }

  const needsDetails = ["specimen", "styles", "glyphs", "features", "axes", "info"].includes(state.tab);
  if (!face.available) return;
  if (needsDetails && !state.details.has(face.id)) loadDetails(face);
  if (state.tab === "languages" && !state.languages.has(face.id)) loadLanguages(face);
}

async function loadDetails(face: Face) {
  try {
    state.details.set(face.id, await api.faceDetails(fileId(face)));
  } catch (e) {
    toast(String(e), true);
    return;
  }
  renderDetail();
}

const outlineKey = (face: Face, cp: number) => `${fileId(face)}:${cp}`;
const askedOutlines = new Set<string>();

async function loadOutline(face: Face, cp: number) {
  const key = outlineKey(face, cp);
  if (state.outlines.has(key) || askedOutlines.has(key)) return;
  askedOutlines.add(key);
  try {
    state.outlines.set(key, await api.glyphOutline(fileId(face), cp));
  } catch {
    state.outlines.set(key, null);
  }
  askedOutlines.delete(key);
  const shown = familyByKey(state.selected);
  if (state.tab === "glyphs" && shown && currentFace(shown).id === face.id) renderDetail();
}

/** The big character of the Glyphs tab: the glyph itself, or its outline once read. */
function heroGlyph(face: Face, cp: number): string {
  if (state.glyphView === "glyph") return `<div class="char-big">${esc(String.fromCodePoint(cp))}</div>`;
  const outline = state.outlines.get(outlineKey(face, cp));
  if (outline === undefined) {
    void loadOutline(face, cp);
    return `<div class="char-outline muted small">${t("Reading the font…")}</div>`;
  }
  return `<div class="char-outline">${outline ? outlineSvg(outline, state.showPoints) : `<span class="muted small">${t("No outline for this character")}</span>`}</div>`;
}

async function loadLanguages(face: Face) {
  try {
    state.languages.set(face.id, await api.languageSupport(fileId(face), LANGUAGES.map((l) => l.sample)));
  } catch (e) {
    toast(String(e), true);
    return;
  }
  renderDetail();
}

const loading = () => `<p class="muted">${t("Reading the font…")}</p>`;

function emptyNote(glyph: string, title: string, text: string) {
  return `<div class="empty small-empty"><div class="empty-glyph">${glyph}</div><h2>${title}</h2><p>${text}</p></div>`;
}

/** A text with the characters a face cannot draw marked, from the characters read in its file. */
function markCovered(raw: string, details?: FaceDetails): string {
  if (!details || details.charactersTruncated) return esc(raw);
  const covered = new Set(details.characters);
  const title = esc(t("This style has no glyph for this character"));
  return [...raw].map((c) => (/[\s\p{Cc}\p{Cf}]/u.test(c) || covered.has(c.codePointAt(0)!) ? esc(c) : `<span class="missing" title="${title}">${esc(c)}</span>`)).join("");
}

function renderTab(fam: Family, face: Face): string {
  const raw = state.previewText || fam.name;
  const text = esc(raw);
  const details = state.details.get(face.id);
  const marked = markCovered(raw, details);
  const font = cssFont(face);

  switch (state.tab) {
    case "specimen": {
      const [p1, p2, p3] = specimen().paragraphs.map(esc);
      return `<div class="specimen" style="font-family:${font}">
        <div class="sp-title">${state.previewText ? marked : esc(specimen().title)}</div>
        <div class="sp-alpha">${esc(specimen().alphabet)}</div>
        <div class="sp-label">24 pt</div><p class="sp-24">${p1}</p>
        <div class="sp-label">16 pt</div><p class="sp-16">${p2}</p>
        <div class="sp-label">12 pt</div><p class="sp-12">${p3}</p>
        <div class="sp-label">${t("Figures")}</div><p class="sp-16">${esc(specimen().figures)}</p>
        <div class="sp-label sp-row">${t("On a background")}
          <span class="sp-swatches">${["blue", "red", "green", "purple", "orange", "gray"]
            .map(
              (c) =>
                `<button type="button" class="swatch mini${c === state.tileColor ? " on" : ""}" data-tile-color="${c}" style="background:${TAG_COLORS[c]}" title="${c}"></button>`,
            )
            .join("")}</span>
        </div>
        <div class="sp-tiles">
          <div class="sp-tile paper"><div class="sp-tile-title">${esc(specimen().title)}</div><p>${p1}</p></div>
          <div class="sp-tile" style="background:${tagColor(state.tileColor)}"><p>${esc(fam.name)}</p><div class="sp-tile-title">Aa Bb Cc 123</div></div>
        </div>
      </div>`;
    }

    case "styles": {
      const sizes = [12, 16, 24, 36, 48, 72];
      return `
        <div class="styles">
          ${fam.faces
            .map(
              (f) => `<div class="style-row${f.id === face.id ? " selected" : ""}" data-face="${esc(f.id)}">
                <div class="muted small">${esc(f.style)} · ${f.weight}${f.italic ? ` · ${t("italic")}` : ""}</div>
                <div class="style-preview" style="font-family:${cssFont(f)};font-size:${state.previewSize}px">${f.id === face.id ? marked : text}</div>
              </div>`,
            )
            .join("")}
        </div>
        <h3>${t("Waterfall · {style}", { style: face.style })}</h3>
        <div class="waterfall" style="font-family:${font}">
          ${sizes.map((s) => `<div><span class="muted mono small">${s}</span><span style="font-size:${s}px">${marked}</span></div>`).join("")}
        </div>`;
    }

    case "glyphs": {
      if (!details) return loading();
      const test = GLYPH_GROUPS.find(([k]) => k === state.glyphGroup)?.[2] ?? (() => true);
      const q = state.glyphSearch.trim();
      const hexQuery = q.replace(/^u\+/i, "");
      const shown = details.characters.filter(
        (c) =>
          test(c) &&
          (!q ||
            String.fromCodePoint(c) === q ||
            (/^[0-9a-f]{2,6}$/i.test(hexQuery) && c.toString(16).toUpperCase().includes(hexQuery.toUpperCase()))),
      );
      const cp = state.selectedChar ?? shown.find((c) => c > 0x40) ?? shown[0];
      const hex = (c: number) => c.toString(16).toUpperCase().padStart(4, "0");
      return `
        <div class="glyph-tools">
          <label class="search-field small-search">${icon("search")}
            <input id="glyph-search" type="search" placeholder="${esc(t("Character or code (U+00E9)"))}" value="${esc(state.glyphSearch)}" spellcheck="false" />
          </label>
          <div class="chip-row">${GLYPH_GROUPS.filter(([k, , t]) => k === "all" || details.characters.some(t))
            .map(([k, l]) => `<button type="button" class="filter-chip${state.glyphGroup === k ? " on" : ""}" data-glyph-group="${k}">${esc(t(l))}</button>`)
            .join("")}</div>
        </div>
        ${
          cp !== undefined
            ? `<div class="char-hero${state.glyphView === "outline" ? " outlined" : ""}" style="font-family:${font}">
          ${heroGlyph(face, cp)}
          <div class="char-meta">
            <div class="mono">U+${hex(cp)}${state.glyphView === "outline" ? ` <span class="muted small">${esc(state.outlines.get(outlineKey(face, cp))?.name ?? "")}</span>` : ""}</div>
            <div class="chip-row">
              <button type="button" class="filter-chip${state.glyphView === "glyph" ? " on" : ""}" data-glyph-view="glyph">${t("Glyph")}</button>
              <button type="button" class="filter-chip${state.glyphView === "outline" ? " on" : ""}" data-glyph-view="outline">${t("Outline")}</button>
            </div>
            <div class="muted small">${t("{shown} of {total} characters · {glyphs} glyphs", { shown: shown.length, total: `${details.characters.length}${details.charactersTruncated ? "+" : ""}`, glyphs: face.glyphCount })}</div>
            <div class="chip-row">
              <button data-action="copy-char" data-cp="${cp}">${t("Copy")}</button>
              ${state.glyphView === "outline" ? `<button type="button" data-action="copy-svg" data-cp="${cp}">${t("Copy the SVG")}</button><label class="check"><input type="checkbox" data-outline-points${state.showPoints ? " checked" : ""} /> ${t("Points")}</label>` : ""}
            </div>
          </div>
        </div>`
            : ""
        }
        <div class="char-grid" style="font-family:${font}">
          ${shown
            .map(
              (c) =>
                `<button class="char${c === cp ? " on" : ""}" data-cp="${c}" title="${esc(t("U+{hex}, double-click to copy", { hex: hex(c) }))}"><span>${esc(String.fromCodePoint(c))}</span><small>${hex(c)}</small></button>`,
            )
            .join("")}
        </div>
        ${shown.length ? "" : `<p class="muted">${t("No characters match.")}</p>`}`;
    }

    case "languages": {
      const support = state.languages.get(face.id);
      if (!support) return loading();
      const yes = support.filter(Boolean).length;
      const rows = LANGUAGES.map((l, i) => ({ ...l, ok: support[i] })).filter(
        (l) => state.languageFilter === "all" || (state.languageFilter === "yes") === l.ok,
      );
      const seg = (v: string, label: string, n: number) =>
        `<button type="button" data-language-filter="${v}" class="${state.languageFilter === v ? "on" : ""}">${label} <span class="count">${n}</span></button>`;
      return `<div class="segmented small-seg lang-seg">
          ${seg("all", t("All"), LANGUAGES.length)}${seg("yes", t("Supported"), yes)}${seg("no", t("Missing"), LANGUAGES.length - yes)}
        </div>
        <div class="languages">
          ${rows
            .map(
              (l) => `<div class="lang${l.ok ? "" : " missing"}">
                <div class="lang-name">${esc(t(l.name))}${l.ok ? "" : ` <span class="miss">${t("missing characters")}</span>`}</div>
                <div class="lang-sample" style="font-family:${font}"${l.rtl ? ' dir="rtl"' : ""}>${esc(l.sample)}</div>
              </div>`,
            )
            .join("")}
        </div>`;
    }

    case "info": {
      const folder = face.path.replace(/[\\/][^\\/]*$/, "");
      const file = face.path.slice(folder.length + 1);
      const rows: [string, string | number | null | undefined][] = [
        [t("Family"), face.family],
        [t("Style"), face.style],
        [t("Full name"), face.fullName],
        ["PostScript", face.psName],
        [t("Classification"), classLabels()[face.classification]],
        [t("Format"), details?.format ?? formatOf(face.path)],
        [t("Size"), details ? sizeOf(details.fileSize) : null],
        [t("Weight"), face.weight],
        [t("Italic"), face.italic ? t("Yes") : t("No")],
        [t("Monospaced"), face.mono ? t("Yes") : t("No")],
        [t("Glyphs"), face.glyphCount],
        [t("Version"), face.version],
        [t("Designer"), face.designer],
        [t("Foundry"), face.manufacturer],
        [t("License"), details?.license],
        ["Copyright", details?.copyright],
        [fam.system ? t("File date") : t("Added on"), dateOf(face.addedAt)],
      ];
      return `<dl class="info">
        ${rows
          .filter(([, v]) => v !== null && v !== undefined && v !== "")
          .map(([k, v]) => `<dt>${k}</dt><dd>${esc(v)}</dd>`)
          .join("")}
          <dt>${t("File")}</dt><dd><div class="file-row"><div>${esc(file)}<div class="muted small">${esc(folder)}</div></div>
            <button class="tool" data-action="reveal" data-path="${esc(face.path)}" title="${esc(t("Show in folder"))}">${icon("folder")}</button></div></dd>
        </dl>${renderVersions(face)}`;
    }

    case "features": {
      if (!details) return loading();
      if (!details.features.length)
        return emptyNote(`<span style="font-family:${font}">fi</span>`, t("No OpenType features"), esc(t("{name} declares none.", { name: fam.name })));
      const settingsCSS = [...state.features.entries()].map(([t, on]) => `'${cssTag(t)}' ${on ? 1 : 0}`).join(", ");
      return `
        <div class="feature-preview" style="font-family:${font};font-size:${Math.max(state.previewSize, 28)}px;font-feature-settings:${settingsCSS || "normal"}" contenteditable="plaintext-only" spellcheck="false">${text} 0123456789 1/2 fi fl</div>
        <div class="muted small">${t("{count}. Click to turn it on or off in the preview", { count: tn(details.features.length, "{n} feature", "{n} features") })}</div>
        <div class="features">
          ${details.features
            .map((tag) => {
              const on = state.features.get(tag) ?? DEFAULT_ON.has(tag);
              const label = featureLabel(tag);
              return `<div class="feature"><button type="button" class="switch${on ? " on" : ""}" data-feature="${esc(tag)}" role="switch" aria-checked="${on}" aria-label="${esc(label)}"><span></span></button>
                <span>${esc(label)}</span><span class="mono muted">${esc(tag)}</span></div>`;
            })
            .join("")}
        </div>`;
    }

    case "axes": {
      if (!details) return loading();
      const settingsCSS = details.axes.map((a) => `'${cssTag(a.tag)}' ${state.axes.get(a.tag) ?? a.default}`).join(", ");
      return `
        <div class="feature-preview" style="font-family:${font};font-size:${Math.max(state.previewSize, 36)}px;font-variation-settings:${settingsCSS}">${text}</div>
        ${
          details.instances.length
            ? `<div class="instances">${details.instances
                .map((inst, i) => `<button type="button" class="instance${instanceOn(details, inst) ? " on" : ""}" data-action="instance" data-index="${i}">${esc(inst.name)}</button>`)
                .join("")}</div>`
            : ""
        }
        <div class="axes">
          ${details.axes
            .map((a) => {
              const v = state.axes.get(a.tag) ?? a.default;
              return `<label class="axis"><span>${esc(a.name)} <span class="muted mono">${esc(a.tag)}</span></span>
                <input type="range" data-axis="${esc(a.tag)}" min="${a.min}" max="${a.max}" step="${a.max - a.min > 20 ? 1 : 0.1}" value="${v}"/>
                <span class="mono small">${Math.round(v * 10) / 10}</span></label>`;
            })
            .join("")}
          <button data-action="reset-axes">${t("Default values")}</button>
        </div>`;
    }
  }
}

/** Whether the sliders are on a named instance (axes left alone are at their default). */
function instanceOn(details: FaceDetails, inst: Instance): boolean {
  return details.axes.every((a) => {
    const want = inst.values.find(([tag]) => tag === a.tag)?.[1] ?? a.default;
    return Math.abs((state.axes.get(a.tag) ?? a.default) - want) < 0.01;
  });
}

/** The versions of a font the library keeps, the default one first. */
function renderVersions(face: Face): string {
  if (!face.versions?.length) return "";
  const row = (v: FaceVersion, isDefault: boolean) => {
    const scope = scopeOfCopy(v.path, v.faceIndex) ?? "none";
    const at = `data-path="${esc(v.path)}" data-index="${v.faceIndex}"`;
    return `<li>
      <div class="version-name">
        ${scope === "none" ? "" : `<span class="dot ${scope}" title="${esc(activationLabels()[scope])}"></span>`}
        <span>${esc(v.version ?? fileName(v.path))}</span>
        ${isDefault ? `<span class="pill">${esc(t("Default"))}</span>` : ""}
        <button class="tool" data-action="reveal" ${at} title="${esc(t("Show in folder"))}">${icon("folder")}</button>
      </div>
      <div class="muted small">${esc(fileName(v.path))}${v.available ? "" : ` · ${esc(t("Not available on this computer"))}`}</div>
      ${
        isDefault || state.lib?.readOnly
          ? ""
          : `<div class="version-actions">
              <button data-action="use-version" ${at} ${v.available ? "" : "disabled"}>${t("Use this version")}</button>
              <button data-action="remove-version" ${at}>${t("Remove this version")}</button>
            </div>`
      }
    </li>`;
  };
  return `<h3>${t("Versions")}</h3>
    <ul class="versions">${row(face, true)}${face.versions.map((v) => row(v, false)).join("")}</ul>`;
}

async function removeVersion(face: Face, path: string, faceIndex: number) {
  const ok = await ask(t("Remove this version of {name}? Its file goes to the Trash if it is in the library and nothing else uses it.", { name: face.fullName }), {
    title: t("Remove this version"),
    kind: "warning",
    okLabel: t("Remove"),
    cancelLabel: t("Cancel"),
  });
  if (ok) await run(api.removeVersion(face.id, path, faceIndex));
}

// ------------------------------------------------------------------ context menu & toast

interface MenuItem {
  label: string;
  action?: () => void;
  danger?: boolean;
  header?: boolean;
  /** Markup shown before the label. Never built from data. */
  icon?: string;
  /** Changes the library: left out when it is view-only. */
  edit?: boolean;
}

function showMenu(x: number, y: number, all: (MenuItem | "-")[]) {
  const kept = state.lib?.readOnly ? all.filter((it) => it === "-" || !it.edit) : all;
  // Leaving entries out must not leave separators with nothing between them.
  const items = kept.filter((it, i) => it !== "-" || (i > 0 && kept[i - 1] !== "-" && kept.slice(i + 1).some((next) => next !== "-")));
  if (!items.length) return;
  const menu = $("#menu");
  menu.innerHTML = items
    .map((it, i) =>
      it === "-"
        ? `<hr/>`
        : it.header
          ? `<div class="menu-header">${esc(it.label)}</div>`
          : `<button data-index="${i}" class="${it.danger ? "danger" : ""}">${it.icon ?? ""}${esc(it.label)}</button>`,
    )
    .join("");
  menu.hidden = false;
  const rect = menu.getBoundingClientRect();
  menu.style.left = `${Math.max(8, Math.min(x, innerWidth - rect.width - 8))}px`;
  menu.style.top = `${Math.min(y, innerHeight - rect.height - 8)}px`;
  menu.onclick = (e) => {
    const btn = (e.target as HTMLElement).closest<HTMLElement>("button[data-index]");
    if (!btn) return;
    hideMenu();
    (items[+btn.dataset.index!] as MenuItem).action?.();
  };
}

const hideMenu = () => ($("#menu").hidden = true);
const menuBelow = (el: HTMLElement, items: (MenuItem | "-")[]) => {
  const r = el.getBoundingClientRect();
  showMenu(r.left, r.bottom + 4, items);
};

function familyMenu(families: Family[]): (MenuItem | "-")[] {
  const first = families[0];
  const names = families.map((f) => f.name);
  const items: (MenuItem | "-")[] = [];
  if (families.length > 1) items.push({ label: t("Compare"), action: () => openCompare(families) }, "-");
  const starred = families.every((f) => f.starred);
  if (families.some((f) => !f.system && f.paths.length)) {
    items.push(
      { label: t("Activate"), action: () => setScope(families, "persistent") },
      { label: t("Activate temporarily"), action: () => setScope(families, "temporary") },
      { label: t("Deactivate"), action: () => setScope(families, "none") },
      "-",
    );
  }
  items.push(
    { label: starred ? t("Remove from favorites") : t("Add to favorites"), action: () => setStarredAll(families, !starred), edit: true },
    "-",
    { label: t("Add to a collection"), header: true, edit: true },
    ...(state.lib?.collections ?? []).map((c) => ({
      label: `  ${c.name}`,
      edit: true,
      action: () => libraryAction(families, () => api.addToCollection(c.id, names), t("Added to “{name}”", { name: c.name })),
    })),
    { label: `  ${t("New collection…")}`, action: () => newCollection(families), edit: true },
    "-",
    ...tagItems(families),
  );
  if (state.sidebar.startsWith("col:") && state.navPicked.size < 2) {
    const id = state.sidebar.slice(4);
    // Only a font put in this collection itself: one that comes from a collection inside it is removed there.
    const direct = new Set(state.lib?.membership[id] ?? []);
    if (families.some((f) => f.faces.some((face) => direct.has(face.id)))) {
      items.push({ label: t("Remove from this collection"), action: () => run(api.removeFromCollection(id, names)), edit: true });
    }
  }
  items.push("-");
  const installed = families.filter((f) => f.system);
  if (installed.length) items.push({ label: t("Copy the file into the library"), action: () => copyToLibrary(installed), edit: true });
  if (families.length === 1 && first.paths.length) {
    items.push({ label: t("Show in folder"), action: () => revealItemInDir(first.paths[0]).catch((e) => toast(String(e), true)) });
  }
  const kept = families.filter((f) => f.inLibrary);
  if (kept.length) {
    items.push(
      kept.every((f) => f.system)
        ? { label: t("Forget favorite, tags and collections…"), danger: true, action: () => removeFamilies(kept), edit: true }
        : { label: t("Remove from library…"), danger: true, action: () => removeFamilies(kept), edit: true },
    );
  }
  return items;
}

/** Toggle entries for manual tags (smart tags fill themselves). */
function tagItems(families: Family[]): (MenuItem | "-")[] {
  const names = families.map((f) => f.name);
  const manual = (state.lib?.tags ?? []).filter((t) => t.rule === null);
  return [
    { label: t("Tags"), header: true, edit: true },
    ...manual.map((t) => {
      const on = families.every((f) => hasTag(f, t.id));
      return { label: `${on ? "✓" : "  "} ${t.name}`, edit: true, action: () => libraryAction(families, () => api.setTagged(t.id, names, !on)) };
    }),
    { label: `  ${t("New tag…")}`, action: () => newTag(false, families), edit: true },
  ];
}

function tagMenu(id: string): (MenuItem | "-")[] {
  const tag = state.lib?.tags.find((t) => t.id === id);
  if (!tag) return [];
  return [
    { label: t("Activate the tag's fonts"), action: () => setScope(familiesWithTag(id), "persistent") },
    { label: t("Activate temporarily"), action: () => setScope(familiesWithTag(id), "temporary") },
    { label: t("Deactivate the tag's fonts"), action: () => setScope(familiesWithTag(id), "none") },
    "-",
    { label: tag.rule !== null ? t("Edit the rules…") : t("Edit…"), action: () => editExistingTag(tag), edit: true },
    { label: t("New subtag…"), action: () => newTag(false, [], id), edit: true },
    { label: t("New smart subtag…"), action: () => newTag(true, [], id), edit: true },
    "-",
    ...moveItems("tag", id),
    "-",
    {
      label: t("Delete the tag…"),
      danger: true,
      edit: true,
      action: async () => {
        const ok = await ask(t("Delete the tag “{name}”? The fonts are not deleted.", { name: tag.name }), {
          title: t("Delete the tag"),
          kind: "warning",
          okLabel: t("Delete"),
          cancelLabel: t("Cancel"),
        });
        if (ok) run(api.deleteTag(id));
      },
    },
  ];
}

/** "Move to": the top, then every collection or tag but the item itself and what it holds, indented like the sidebar. */
function moveItems(kind: Kind, ids: string | string[]): MenuItem[] {
  const all = typeof ids === "string" ? [ids] : ids;
  const parents = new Set(all.map((id) => nodesOf(kind).find((c) => c.id === id)?.parent ?? null));
  const current = parents.size === 1 ? [...parents][0] : undefined;
  const inside = new Set(all.flatMap((id) => [...within(id, kind)]));
  const move = (parent: string | null) => () =>
    run(
      (async () => {
        for (const id of all) await (kind === "col" ? api.moveCollection(id, parent) : api.moveTag(id, parent));
      })(),
    );
  const places: MenuItem[] = [];
  const list = (parent: string | null, depth: number) => {
    for (const c of childrenOf(parent, kind)) {
      if (inside.has(c.id)) continue;
      places.push({ label: `${current === c.id ? "✓" : "  "} ${"    ".repeat(depth)}${c.name}`, edit: true, action: move(c.id) });
      list(c.id, depth + 1);
    }
  };
  list(null, 0);
  return [{ label: t("Move to"), header: true, edit: true }, { label: `${current === null ? "✓" : "  "} ${t("Top level")}`, edit: true, action: move(null) }, ...places];
}

function collectionMenu(id: string): (MenuItem | "-")[] {
  const collection = state.lib?.collections.find((c) => c.id === id);
  if (!collection) return [];
  return [
    { label: t("Activate the collection"), action: () => setScope(familiesInCollection(id), "persistent") },
    { label: t("Activate temporarily"), action: () => setScope(familiesInCollection(id), "temporary") },
    { label: t("Deactivate the collection"), action: () => setScope(familiesInCollection(id), "none") },
    "-",
    {
      label: t("Rename…"),
      edit: true,
      action: async () => {
        const name = await promptText(t("Rename the collection"), collection.name);
        if (name) run(api.renameCollection(id, name));
      },
    },
    { label: t("New subcollection…"), edit: true, action: () => newCollection([], id) },
    "-",
    ...moveItems("col", id),
    "-",
    { label: t("Delete the collection"), danger: true, action: () => run(api.deleteCollection(id)), edit: true },
  ];
}

let toastTimer: number | undefined;
function toast(message: string, error = false, duration = error ? 6000 : 3000) {
  const el = $("#toast");
  const known: Record<string, string> = {
    [READ_ONLY_ERROR]: t("This library is view-only"),
    [UNREACHABLE_ERROR]: t("This library cannot be reached"),
  };
  el.textContent = known[message] ?? localizeBlocked(message);
  el.classList.toggle("error", error);
  el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (el.hidden = true), duration);
}

// ------------------------------------------------------------------ updates

const RELEASES_URL = "https://github.com/manuelebeh/typeshelf/releases";
const UPDATE_EVERY_MS = 24 * 60 * 60 * 1000;

/** The newer release found by the last check, if any. */
let available: UpdateInfo | null = null;
let updating = false;
/** What the settings say about the last check. */
let updateStatus = "";

function renderUpdateStatus() {
  $("#update-status").textContent = updateStatus;
}

function renderUpdateBanner(progress?: string) {
  const banner = $("#update-banner");
  if (!available) {
    banner.hidden = true;
    return;
  }
  banner.hidden = false;
  $("#update-text").textContent = progress ?? t("Typeshelf {version} is available", { version: available.version });
  const install = $<HTMLButtonElement>("#update-install");
  install.textContent = available.canInstall ? t("Install and restart") : t("Download");
  install.disabled = updating;
  $<HTMLButtonElement>("#update-notes").disabled = updating;
  $<HTMLButtonElement>("#update-later").disabled = updating;
}

/** Asks the backend for a newer release. An automatic check stays quiet when it fails or finds nothing. */
async function checkForUpdate(manual: boolean) {
  settings.updateCheckedAt = Date.now();
  if (manual) {
    updateStatus = t("Checking…");
    renderUpdateStatus();
  }
  try {
    available = await api.updateCheck();
  } catch (e) {
    if (manual) {
      updateStatus = t("Could not check for updates: {error}", { error: String(e) });
      renderUpdateStatus();
    }
    return;
  }
  const current = available?.currentVersion ?? (await getVersion().catch(() => ""));
  updateStatus = available ? t("Version {version} is available", { version: available.version }) : t("Typeshelf {version} is up to date", { version: current });
  renderUpdateStatus();
  // A version skipped with "Later" comes back only when the user asks.
  renderUpdateBanner();
  if (!manual && available?.version === settings.updateSkipped) $("#update-banner").hidden = true;
}

function maybeCheckForUpdate() {
  if (settings.updateCheck && Date.now() - settings.updateCheckedAt >= UPDATE_EVERY_MS) checkForUpdate(false);
}

async function installUpdate() {
  if (!available || updating) return;
  if (!available.canInstall) {
    openUrl(`${RELEASES_URL}/tag/v${available.version}`).catch((e) => toast(String(e), true));
    return;
  }
  updating = true;
  renderUpdateBanner(t("Downloading…"));
  try {
    await api.updateInstall(({ done, total }) => {
      if (total) renderUpdateBanner(t("Downloading… {percent} %", { percent: Math.min(100, Math.floor((done / total) * 100)) }));
    });
    // The app restarts as soon as the update is installed.
    renderUpdateBanner(t("Restarting…"));
  } catch (e) {
    updating = false;
    renderUpdateBanner();
    toast(t("The update failed: {error}", { error: String(e) }), true);
  }
}

// ------------------------------------------------------------------ events

/** What a drag from the list carries: the keys of the families, as JSON. */
const FAMILY_TYPE = "application/x-typeshelf-family";

function draggedFamilies(data: string): Family[] {
  try {
    const keys: unknown = JSON.parse(data);
    return Array.isArray(keys) ? keys.flatMap((k) => familyByKey(String(k)) ?? []) : [];
  } catch {
    return [];
  }
}

const isSelected = (key: string) => key === state.selected || state.picked.has(key);

/** The families ticked together, in the order of the list: empty with a single selection. */
function pickedFamilies(): Family[] {
  return state.picked.size > 1 ? visibleFamilies().filter((f) => state.picked.has(f.key)) : [];
}

/** What an action on `fam` reaches: the whole selection when `fam` is part of it. */
const targetsOf = (fam: Family): Family[] => (state.picked.has(fam.key) ? pickedFamilies() : [fam]);

/** Forgets the ticked families that are not in `keys` any more. */
function prunePicked(keys: Iterable<string>) {
  if (!state.picked.size) return;
  const present = new Set(keys);
  const left = [...state.picked].filter((k) => present.has(k));
  state.picked = left.length > 1 ? new Set(left) : new Set();
}

function markSelection() {
  $("#family-list")
    .querySelectorAll<HTMLElement>(".font-card, .t-row:not(.t-face)")
    .forEach((row) => row.classList.toggle("selected", isSelected(row.dataset.family!)));
}

/** ⌘ or Ctrl click: adds a family to the selection or takes it out. */
function togglePicked(key: string) {
  const set = new Set(state.picked);
  if (!set.size && state.selected && !state.selected.startsWith("g:")) set.add(state.selected);
  set.has(key) ? set.delete(key) : set.add(key);
  state.anchor = key;
  const focus = set.has(key) ? key : ([...set].pop() ?? null);
  setPicked(set, focus);
}

/** Shift click or arrow: selects the families from the anchor to `key`. */
function pickRange(key: string) {
  const keys = visibleFamilies().map((f) => f.key);
  const from = keys.indexOf(state.anchor ?? state.selected ?? key);
  const to = keys.indexOf(key);
  if (to < 0) return;
  if (from < 0) return selectFamily(key);
  setPicked(new Set(keys.slice(Math.min(from, to), Math.max(from, to) + 1)), key);
}

function setPicked(set: Set<string>, focus: string | null) {
  state.picked = set.size > 1 ? set : new Set();
  selectFamily(focus ?? [...set][0] ?? null, null, true);
}

function selectFamily(key: string | null, faceId: string | null = null, keepPicked = false) {
  if (!keepPicked) {
    state.picked = new Set();
    state.anchor = key;
  }
  if (state.selected !== key) {
    state.selected = key;
    state.features.clear();
    state.axes.clear();
    state.selectedChar = null;
    state.faceId = null;
  }
  if (faceId) state.faceId = faceId;
  if (trail.current) trail.current.selected = state.selected;
  markSelection();
  renderDetail();
  if (designActive()) {
    refreshDesignFaces();
    renderDesignBar();
  }
}

function applyFilter(name: string, value: string) {
  const f = state.filter;
  if (name === "save") return void newSmartSet();
  if (name === "reset") state.filter = emptyFilter();
  else if (name === "status") f.status = value as typeof f.status;
  else if (name === "source") f.source = value as typeof f.source;
  else if (name === "class") f.classes.has(value) ? f.classes.delete(value) : f.classes.add(value);
  else if (name === "variable" || name === "mono" || name === "italic") f[name] = !f[name];
  else if (name === "weight" || name === "width" || name === "styles") {
    // A preset clicked again goes back to the whole scale.
    const preset = rangePresets[name][value];
    f[name] = sameRange(f[name], preset) ? [...rangeScales[name]] : [...preset];
  } else if (name === "feature") f.features.has(value) ? f.features.delete(value) : f.features.add(value);
  else if (name === "allFeatures") state.allFeatures = !state.allFeatures;
  else if (name === "allScripts") state.allScripts = !state.allScripts;
  else if (name === "pin") {
    const layout = settings.filterLayout;
    layout.pinned = layout.pinned.includes(value) ? layout.pinned.filter((id) => id !== value) : [...layout.pinned, value];
    settings.filterLayout = layout;
  } else if (name === "resetLayout") settings.filterLayout = { order: [], pinned: [] };
  else if ((SET_FILTERS as readonly string[]).includes(name)) {
    const wanted = f[name as SetFilter];
    wanted.has(value) ? wanted.delete(value) : wanted.add(value);
  }
  renderList();
}

function applyGoogleFilter(name: string, value: string) {
  const f = state.googleFilter;
  if (name === "reset") state.googleFilter = emptyGoogleFilter();
  else if (name === "class") f.classes.has(value) ? f.classes.delete(value) : f.classes.add(value);
  else if (name === "variable" || name === "italic" || name === "hideInstalled") f[name] = !f[name];
  renderList();
}

function wire() {
  const sidebar = $("#sidebar");
  $("#library-button").insertAdjacentHTML("beforeend", icon("chevron", 14));
  $("#library-button").addEventListener("click", (e) => showLibraryMenu(e.currentTarget as HTMLElement));
  sidebar.addEventListener("click", (e) => {
    const target = e.target as HTMLElement;
    if (target.closest("#new-collection")) return void newCollection();
    const fold = target.closest<HTMLElement>("[data-fold]");
    if (fold) {
      const id = fold.dataset.fold!;
      openCollections.has(id) ? openCollections.delete(id) : openCollections.add(id);
      saveOpenCollections();
      return renderSidebar();
    }
    const addTag = target.closest<HTMLElement>("#new-tag");
    if (addTag)
      return menuBelow(addTag, [
        { label: t("New tag…"), action: () => newTag(false) },
        { label: t("New smart tag…"), action: () => newTag(true) },
      ]);
    const nav = target.closest<HTMLElement>("[data-nav]");
    if (nav && (e.metaKey || e.ctrlKey || e.shiftKey) && pickNav(nav.dataset.nav!, e.shiftKey)) return;
    if (nav) {
      state.sidebar = nav.dataset.nav!;
      state.navPicked = new Set();
      state.picked = new Set();
      state.compare = null;
      if (isInsights()) {
        state.insightsView = "overview";
        state.insightsSelected.clear();
        loadInsights(true);
      }
      if (state.sidebar === "google" && !state.google) loadGoogle();
      render();
      $("#family-list").scrollTop = 0;
    }
  });
  sidebar.addEventListener("mousedown", (e) => {
    if (e.shiftKey) e.preventDefault(); // else the web view selects the text between the two clicks
  });
  sidebar.addEventListener("contextmenu", (e) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>("[data-collection], [data-tag], [data-set]");
    if (!el) return;
    e.preventDefault();
    const { collection, tag, set } = el.dataset;
    const key = collection ? `col:${collection}` : tag ? `tag:${tag}` : `set:${set}`;
    if (state.navPicked.has(key)) return showMenu(e.clientX, e.clientY, navMenu([...state.navPicked]));
    showMenu(e.clientX, e.clientY, collection ? collectionMenu(collection) : tag ? tagMenu(tag) : smartSetMenu(set!));
  });
  // Drag a collection or a tag onto another of its kind to put it inside, or onto the heading of
  // its section for the top.
  const NODE_TYPE = "application/x-typeshelf-node";
  let dragged: { kind: Kind; ids: string[] } | null = null;
  const nodeDrop = (e: DragEvent) => {
    if (!dragged || !e.dataTransfer?.types.includes(NODE_TYPE)) return null;
    const attr = dragged.kind === "col" ? "collection" : "tag";
    return (e.target as HTMLElement).closest<HTMLElement>(`[data-${attr}], [data-${attr === "tag" ? "tags" : "collections"}-top]`);
  };
  sidebar.addEventListener("dragstart", (e) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>("[data-collection], [data-tag]");
    if (!el || !e.dataTransfer) return;
    const kind: Kind = el.dataset.collection ? "col" : "tag";
    const id = el.dataset.collection ?? el.dataset.tag!;
    // Dragging one of the ticked items takes all of them.
    const ticked = [...state.navPicked].filter((k) => k.startsWith(`${kind}:`)).map((k) => k.slice(kind.length + 1));
    dragged = { kind, ids: ticked.includes(id) ? ticked : [id] };
    e.dataTransfer.setData(NODE_TYPE, dragged.ids.join(","));
    e.dataTransfer.effectAllowed = "move";
  });
  sidebar.addEventListener("dragend", () => (dragged = null));
  sidebar.addEventListener("dragover", (e) => {
    const el = nodeDrop(e);
    if (!el || !canEdit()) return;
    e.preventDefault();
    el.classList.add("drop-target");
  });
  sidebar.addEventListener("dragleave", (e) =>
    (e.target as HTMLElement).closest("[data-collection], [data-collections-top], [data-tag], [data-tags-top]")?.classList.remove("drop-target"),
  );
  sidebar.addEventListener("drop", (e) => {
    const el = nodeDrop(e);
    if (!el || !dragged) return;
    e.preventDefault();
    el.classList.remove("drop-target");
    const { kind, ids } = dragged;
    dragged = null;
    const parent = (kind === "col" ? el.dataset.collection : el.dataset.tag) ?? null;
    if (parent && ids.some((id) => within(id, kind).has(parent))) return toast(t("Cannot go inside itself"), true);
    const moving = ids.filter((id) => (nodesOf(kind).find((c) => c.id === id)?.parent ?? null) !== parent);
    if (!moving.length) return;
    if (parent) {
      openCollections.add(parent);
      saveOpenCollections();
    }
    void run(
      (async () => {
        for (const id of moving) await (kind === "col" ? api.moveCollection(id, parent) : api.moveTag(id, parent));
      })(),
    );
  });
  // Drag a family from the list onto a collection or a manual tag.
  const dropTarget = (e: Event) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>("[data-collection], [data-tag]");
    if (el?.dataset.tag && state.lib?.tags.find((t) => t.id === el.dataset.tag)?.rule !== null) return null;
    return el;
  };
  sidebar.addEventListener("dragover", (e) => {
    const el = dropTarget(e);
    if (el && e.dataTransfer?.types.includes(FAMILY_TYPE)) {
      e.preventDefault();
      el.classList.add("drop-target");
    }
  });
  sidebar.addEventListener("dragleave", (e) =>
    (e.target as HTMLElement).closest("[data-collection], [data-tag]")?.classList.remove("drop-target"),
  );
  sidebar.addEventListener("drop", (e) => {
    const el = dropTarget(e);
    const families = draggedFamilies(e.dataTransfer?.getData(FAMILY_TYPE) ?? "");
    if (!el || !families.length) return;
    e.preventDefault();
    el.classList.remove("drop-target");
    const names = families.map((f) => f.name);
    if (el.dataset.tag) {
      const tag = state.lib?.tags.find((t) => t.id === el.dataset.tag);
      return void libraryAction(families, () => api.setTagged(el.dataset.tag!, names, true), t("Tag “{name}” added", { name: tag?.name ?? "" }));
    }
    const collection = state.lib?.collections.find((c) => c.id === el.dataset.collection);
    libraryAction(families, () => api.addToCollection(el.dataset.collection!, names), t("Added to “{name}”", { name: collection?.name ?? "" }));
  });

  const list = $("#family-list");
  list.addEventListener("change", (e) => {
    if (isIcons()) return iconsChange(e.target as HTMLElement);
    if (state.compare) return compareChange(e.target as HTMLElement);
    const box = e.target as HTMLInputElement;
    if (!box.dataset.path) return;
    box.checked ? state.insightsSelected.add(box.dataset.path) : state.insightsSelected.delete(box.dataset.path);
    const scroll = list.scrollTop;
    renderList();
    list.scrollTop = scroll;
  });
  list.addEventListener("click", (e) => {
    const target = e.target as HTMLElement;
    if (isInsights()) return insightsClick(target);
    if (isIcons()) return iconsClick(target);
    if (state.compare) return compareClick(target);
    if (target.closest('[data-action="import"]')) return void importDialog();
    const filter = target.closest<HTMLElement>("[data-filter]");
    if (filter) return applyFilter(filter.dataset.filter!, filter.dataset.value ?? "");
    const gfilter = target.closest<HTMLElement>("[data-gfilter]");
    if (gfilter) return applyGoogleFilter(gfilter.dataset.gfilter!, gfilter.dataset.value ?? "");
    if (isGoogle()) {
      const action = target.closest<HTMLElement>("[data-action]")?.dataset.action;
      if (action === "gf-retry") return void loadGoogle();
      if (action === "gf-update-all") return void googleUpdateAll();
      if (action === "gf-more") {
        state.googleLimit += GOOGLE_PAGE;
        return renderList();
      }
      const name = target.closest<HTMLElement>("[data-gfamily]")?.dataset.gfamily;
      if (!name) return;
      if (action === "gf-install") return void googleInstall(name, true);
      if (action === "gf-update") return void googleUpdate(name);
      if (action === "gf-show") return showInLibrary(name);
      return selectFamily(`g:${name}`);
    }
    const columnsButton = target.closest<HTMLElement>("[data-action='columns']");
    if (columnsButton) return columnsMenu(columnsButton);
    const sort = target.closest<HTMLElement>("[data-sort]");
    if (sort) {
      const key = sort.dataset.sort as Sort;
      state.sort = key === "name" && state.sort === "name" ? "name-desc" : key;
      return renderList();
    }
    const row = target.closest<HTMLElement>("[data-family]");
    const fam = row && familyByKey(row.dataset.family!);
    if (!row || !fam) return;
    const action = target.closest<HTMLElement>("[data-action]")?.dataset.action;
    if (action === "star") return void setStarred(fam, !fam.starred);
    if (action === "toggle") return void setScope(targetsOf(fam), activation(fam) === "inactive" ? "persistent" : "none");
    if (action === "expand") {
      state.expanded.has(fam.key) ? state.expanded.delete(fam.key) : state.expanded.add(fam.key);
      return renderList();
    }
    if (!row.dataset.face && (e.metaKey || e.ctrlKey || e.shiftKey)) return e.shiftKey ? pickRange(fam.key) : togglePicked(fam.key);
    if (e.detail === 1 && designActive()) designClick = { family: fam.key, face: row.dataset.face };
    selectFamily(fam.key, row.dataset.face ?? null);
  });
  // "Preview in your design" applies on double-click. The first click may open the details and
  // move the cards, so the second one acts on what the first one chose, wherever it lands.
  let designClick: { family: string; face?: string } | null = null;
  document.addEventListener(
    "click",
    (e) => {
      if (e.detail === 1) designClick = null;
      if (e.detail !== 2 || !designClick || !designActive()) return;
      e.stopPropagation();
      e.preventDefault();
      void applyToDesign(designClick.family, designClick.face);
      designClick = null;
    },
    true,
  );
  // Moving across the preview of a family with several styles runs through them, following the pointer.
  const STYLES_AT_HOVER = 24;
  let cycle: { row: HTMLElement; faces: Face[]; at: number } | null = null;
  const stopCycle = () => {
    if (!cycle) return;
    const { row } = cycle;
    cycle = null;
    const fam = familyByKey(row.dataset.family!);
    if (!fam || !row.isConnected) return;
    const preview = row.querySelector<HTMLElement>(".preview, .t-preview");
    if (preview) {
      preview.style.fontFamily = cssFont(cardFace(fam));
      delete preview.dataset.hover;
      preview.innerHTML = markMissing(preview.textContent ?? "", cardFace(fam));
    }
    const meta = row.querySelector<HTMLElement>(".card-meta");
    if (meta) meta.textContent = `· ${tn(fam.faces.length, "{n} style", "{n} styles")}`;
  };
  list.addEventListener("mouseover", (e) => {
    const row = (e.target as HTMLElement).closest<HTMLElement>(".font-card, .t-row:not(.t-face)");
    if (row === (cycle?.row ?? null)) return;
    stopCycle();
    const fam = row && familyByKey(row.dataset.family ?? "");
    const faces = fam ? fam.faces.filter((f) => f.available).slice(0, STYLES_AT_HOVER) : [];
    if (!row || !fam || faces.length < 2 || designActive() || state.compare || isInsights() || isGoogle() || familyList.moving) return;
    // Declare and fetch the styles now, so that passing over one does not flash the fallback font.
    for (const face of faces) void document.fonts.load(`16px ${cssFont(face)}`);
    cycle = { row, faces, at: Math.max(0, faces.indexOf(cardFace(fam))) };
  });
  list.addEventListener(
    "pointermove",
    (e) => {
      if (!cycle || familyList.moving) return;
      const preview = cycle.row.querySelector<HTMLElement>(".preview, .t-preview");
      if (!preview || !(e.target as HTMLElement).closest(".preview, .t-preview")) return;
      const box = preview.getBoundingClientRect();
      if (!box.width) return;
      const ratio = Math.min(0.999, Math.max(0, (e.clientX - box.left) / box.width));
      const at = Math.floor(ratio * cycle.faces.length);
      if (at === cycle.at) return;
      cycle.at = at;
      preview.style.fontFamily = cssFont(cycle.faces[at]);
      preview.dataset.hover = "1";
      preview.innerHTML = markMissing(preview.textContent ?? "", cycle.faces[at]);
      const meta = cycle.row.querySelector<HTMLElement>(".card-meta");
      if (meta) meta.textContent = `· ${cycle.faces[at].style}`;
    },
    { passive: true },
  );
  list.addEventListener("mouseleave", stopCycle);
  list.addEventListener("scroll", stopCycle, { passive: true });

  list.addEventListener("mousedown", (e) => {
    if (e.shiftKey) e.preventDefault(); // else the web view selects the text between the two clicks
  });
  list.addEventListener("dblclick", (e) => {
    const row = (e.target as HTMLElement).closest<HTMLElement>("[data-family]");
    if (!row || (e.target as HTMLElement).closest("button") || designActive() || e.metaKey || e.ctrlKey || e.shiftKey) return;
    settings.inspector = true;
    selectFamily(row.dataset.family!);
  });
  list.addEventListener("contextmenu", (e) => {
    const row = (e.target as HTMLElement).closest<HTMLElement>("[data-family]");
    const fam = row && familyByKey(row.dataset.family!);
    if (!fam) return;
    e.preventDefault();
    const faceId = row.dataset.face ?? null;
    if (!faceId && state.picked.has(fam.key)) return showMenu(e.clientX, e.clientY, familyMenu(pickedFamilies()));
    selectFamily(fam.key, faceId);
    const face = fam.faces.find((f) => f.id === faceId);
    applyItems(fam, face).then((apply) => showMenu(e.clientX, e.clientY, [...apply, "-", ...familyMenu([fam])]));
  });
  list.addEventListener("contextmenu", (e) => {
    if (!(e.target as HTMLElement).closest(".t-head")) return;
    e.preventDefault();
    columnsMenu({ x: e.clientX, y: e.clientY });
  });
  // The columns of the table are moved by dragging their title.
  let draggedColumn: ColumnId | null = null;
  const columnAt = (e: DragEvent) => (e.target as HTMLElement).closest<HTMLElement>(".t-head [data-col]");
  list.addEventListener("dragstart", (e) => {
    const col = columnAt(e);
    if (!col || !e.dataTransfer) return;
    draggedColumn = col.dataset.col as ColumnId;
    e.dataTransfer.setData("text/plain", draggedColumn);
    e.dataTransfer.effectAllowed = "move";
    e.stopPropagation();
  }, true);
  list.addEventListener("dragover", (e) => {
    if (draggedColumn && columnAt(e)) e.preventDefault();
  });
  list.addEventListener("drop", (e) => {
    const target = columnAt(e);
    if (!draggedColumn || !target) return;
    e.preventDefault();
    const over = target.dataset.col as ColumnId;
    const columns = settings.listColumns;
    // Dropped on a column further right, it goes after it; further left, before it.
    const after = columns.indexOf(draggedColumn) < columns.indexOf(over);
    const next = columns[columns.indexOf(over) + 1] ?? null;
    if (over !== draggedColumn) setColumns(moveColumn(columns, draggedColumn, after ? next : over));
    draggedColumn = null;
  });
  list.addEventListener("dragend", () => (draggedColumn = null));
  list.addEventListener("dragstart", (e) => {
    const row = (e.target as HTMLElement).closest<HTMLElement>("[data-family]");
    if (row && e.dataTransfer) {
      // Dragging one of the ticked families takes all of them.
      const keys = state.picked.has(row.dataset.family!) ? pickedFamilies().map((f) => f.key) : [row.dataset.family!];
      e.dataTransfer.setData(FAMILY_TYPE, JSON.stringify(keys));
      e.dataTransfer.effectAllowed = "copyMove";
      // What would be applied if it is let go over an application: the style of the row, else the family's.
      const fam = familyByKey(row.dataset.family!);
      const face = fam?.faces.find((f) => f.id === row.dataset.face) ?? (fam ? matchingFace(fam) : null);
      draggedFont = face && fam?.paths.length ? face.psName : null;
    }
  });
  // Let go outside every drop zone of Typeshelf: over the canvas of a design application, its plugin applies the font.
  document.addEventListener("dragend", (e) => {
    const psName = draggedFont;
    draggedFont = null;
    if (psName && e.dataTransfer?.dropEffect === "none") dropOnCanvas(psName);
  });
  list.addEventListener("keydown", (e) => {
    if (isInsights() || isIcons() || state.compare) return;
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "a" && !isGoogle()) {
      e.preventDefault();
      const all = visibleFamilies();
      state.anchor = all[0]?.key ?? null;
      return setPicked(new Set(all.map((f) => f.key)), state.selected ?? all[0]?.key ?? null);
    }
    const columns = settings.view === "rows" ? 1 : familyList.active ? familyList.columns : getComputedStyle(list).gridTemplateColumns.split(" ").length;
    const step = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: columns, ArrowUp: -columns }[e.key];
    if (!step) return;
    e.preventDefault();
    const keys = isGoogle()
      ? visibleGoogle()
          .slice(0, state.googleLimit)
          .map((g) => `g:${g.family}`)
      : visibleFamilies().map((f) => f.key);
    const i = state.selected ? keys.indexOf(state.selected) : -1;
    const next = keys[i < 0 ? 0 : Math.max(0, Math.min(keys.length - 1, i + step))];
    if (next) {
      if (e.shiftKey && !isGoogle()) pickRange(next);
      else selectFamily(next);
      revealSelected("nearest");
    }
  });

  $("#filter-bar").addEventListener("click", (e) => {
    const target = e.target as HTMLElement;
    const g = target.closest<HTMLElement>("[data-gfilter]");
    if (g) return applyGoogleFilter(g.dataset.gfilter!, g.dataset.value ?? "");
    const el = target.closest<HTMLElement>("[data-filter]");
    if (el) applyFilter(el.dataset.filter!, el.dataset.value ?? "");
  });
  let draggedGroup: string | null = null;
  const bar = $("#filter-bar");
  bar.addEventListener("dragstart", (e) => {
    const grip = (e.target as HTMLElement).closest<HTMLElement>("[data-drag]");
    if (!grip) return;
    draggedGroup = grip.dataset.drag!;
    e.dataTransfer?.setData("text/plain", draggedGroup);
    if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
  });
  bar.addEventListener("dragover", (e) => {
    if (draggedGroup && (e.target as HTMLElement).closest("[data-group]")) e.preventDefault();
  });
  bar.addEventListener("drop", (e) => {
    const over = (e.target as HTMLElement).closest<HTMLElement>("[data-group]")?.dataset.group;
    if (!draggedGroup || !over) return;
    e.preventDefault();
    const layout = settings.filterLayout;
    layout.order = moveGroup(arrangeGroups(state.filterIds, layout), draggedGroup, over);
    settings.filterLayout = layout;
    draggedGroup = null;
    renderList();
  });
  bar.addEventListener("dragend", () => (draggedGroup = null));
  $("#filter-bar").addEventListener("input", (e) => {
    const input = e.target as HTMLInputElement;
    if (input.dataset.range) applyRange(input);
  });
  $("#filter-bar").addEventListener("change", (e) => {
    const { range, end } = (e.target as HTMLInputElement).dataset;
    if (!range) return;
    renderList();
    $(`#filter-bar [data-range="${range}"][data-end="${end}"]`).focus(); // keep the arrow keys working
  });
  $("#filter-button").addEventListener("click", () => {
    state.showFilters = !state.showFilters;
    renderList();
  });
  $("#search-in").addEventListener("click", (e) =>
    menuBelow(
      e.currentTarget as HTMLElement,
      (Object.entries(searchInLabels()) as [SearchIn, string][]).map(([key, label]) => ({
        label: `${settings.searchIn === key ? "✓" : "  "} ${label}`,
        action: () => {
          settings.searchIn = key;
          renderList();
        },
      })),
    ),
  );
  $("#sort-button").addEventListener("click", (e) =>
    menuBelow(
      e.currentTarget as HTMLElement,
      isGoogle()
        ? (Object.entries(googleSortLabels()) as [GoogleSort, string][]).map(([key, label]) => ({
            label: `${state.googleSort === key ? "✓" : "  "} ${label}`,
            action: () => {
              state.googleSort = key;
              renderList();
            },
          }))
        : (Object.entries(sortLabels()) as [MenuSort, string][]).map(([key, label]) => ({
        label: `${state.sort === key ? "✓" : "  "} ${label}`,
        action: () => {
          state.sort = key;
          renderList();
        },
      })),
    ),
  );

  const detail = $("#detail");
  detail.addEventListener("input", (e) => {
    const field = e.target as HTMLTextAreaElement;
    if (field.id !== "note" || !state.lib) return;
    const family = field.dataset.family!;
    if (noteDraft && noteDraft.family !== family) saveNote();
    noteDraft = { library: state.lib.id, family, text: field.value };
    clearTimeout(noteTimer);
    noteTimer = window.setTimeout(saveNote, 800);
  });
  detail.addEventListener("focusout", (e) => {
    if ((e.target as HTMLElement).id === "note") saveNote();
  });
  detail.addEventListener("contextmenu", (e) => {
    const row = (e.target as HTMLElement).closest<HTMLElement>(".style-row[data-face]");
    const fam = familyByKey(state.selected);
    const face = row && fam?.faces.find((f) => f.id === row.dataset.face);
    if (!fam || !face) return;
    e.preventDefault();
    applyItems(fam, face).then((apply) => showMenu(e.clientX, e.clientY, apply));
  });
  detail.addEventListener("click", (e) => {
    const target = e.target as HTMLElement;
    if (state.selected?.startsWith("g:")) {
      const name = state.selected.slice(2);
      const action = target.closest<HTMLElement>("[data-action]")?.dataset.action;
      if (action === "close") return selectFamily(null);
      if (action === "gf-install") return void googleInstall(name, true);
      if (action === "gf-update") return void googleUpdate(name);
      if (action === "gf-download") return void googleInstall(name, false);
      if (action === "gf-show") return showInLibrary(name);
      return;
    }
    const fam = familyByKey(state.selected);
    if (!fam) return;
    const scope = target.closest<HTMLElement>("[data-scope]")?.dataset.scope as Scope | undefined;
    if (scope) return void setScope(targetsOf(fam), scope);
    const tab = target.closest<HTMLElement>("[data-tab]")?.dataset.tab as Tab | undefined;
    if (tab) {
      state.tab = tab;
      return renderDetail();
    }
    const faceRow = target.closest<HTMLElement>("[data-face]");
    if (faceRow) {
      state.faceId = faceRow.dataset.face!;
      if (designActive()) refreshDesignFaces();
      return renderDetail();
    }
    const view = target.closest<HTMLElement>("[data-glyph-view]");
    if (view) {
      state.glyphView = view.dataset.glyphView as "glyph" | "outline";
      return renderDetail();
    }
    const char = target.closest<HTMLElement>(".char[data-cp]");
    if (char) {
      state.selectedChar = +char.dataset.cp!;
      return renderDetail();
    }
    const group = target.closest<HTMLElement>("[data-glyph-group]");
    if (group) {
      state.glyphGroup = group.dataset.glyphGroup!;
      state.selectedChar = null;
      return renderDetail();
    }
    const languageFilter = target.closest<HTMLElement>("[data-language-filter]");
    if (languageFilter) {
      state.languageFilter = languageFilter.dataset.languageFilter as typeof state.languageFilter;
      return renderDetail();
    }
    const tile = target.closest<HTMLElement>("[data-tile-color]");
    if (tile) {
      state.tileColor = tile.dataset.tileColor!;
      return renderDetail();
    }
    const feature = target.closest<HTMLElement>("[data-feature]");
    if (feature) {
      const tag = feature.dataset.feature!;
      state.features.set(tag, !(state.features.get(tag) ?? DEFAULT_ON.has(tag)));
      return renderDetail();
    }
    const actionEl = target.closest<HTMLElement>("[data-action]");
    switch (actionEl?.dataset.action) {
      case "star": {
        const group = targetsOf(fam);
        return void setStarredAll(group, !group.every((f) => f.starred));
      }
      case "more":
        if (state.picked.has(fam.key)) return menuBelow(actionEl, familyMenu(pickedFamilies()));
        return void applyItems(fam).then((apply) => menuBelow(actionEl, [...apply, "-", ...familyMenu([fam])]));
      case "close":
        return selectFamily(null);
      case "tags":
        return menuBelow(actionEl, tagItems(targetsOf(fam)));
      case "compare":
        return openCompare(pickedFamilies());
      case "reveal":
        return void revealItemInDir(actionEl.dataset.path!).catch((err) => toast(String(err), true));
      case "adobe-web":
        return void openUrl(`https://fonts.adobe.com/search?query=${encodeURIComponent(fam.name)}`).catch((err) => toast(String(err), true));
      case "copy-char":
        return copyChar(actionEl.dataset.cp);
      case "copy-svg": {
        const outline = state.outlines.get(outlineKey(currentFace(fam), +actionEl.dataset.cp!));
        if (!outline) return;
        return void navigator.clipboard.writeText(outlineFile(outline)).then(
          () => toast(t("SVG copied")),
          () => toast(t("Copy failed"), true),
        );
      }
      case "instance": {
        const details = state.details.get(currentFace(fam).id);
        const inst = details?.instances[+actionEl.dataset.index!];
        if (!details || !inst) return;
        state.axes.clear();
        for (const [tag, value] of inst.values) if (details.axes.some((a) => a.tag === tag)) state.axes.set(tag, value);
        return renderDetail();
      }
      case "reset-axes":
        state.axes.clear();
        return renderDetail();
      case "use-version":
      case "remove-version": {
        const face = currentFace(fam);
        const { path, index } = actionEl.dataset;
        if (!canEdit()) return;
        if (actionEl.dataset.action === "remove-version") return void removeVersion(face, path!, +index!);
        return void run(api.useVersion(face.id, path!, +index!));
      }
    }
  });
  detail.addEventListener("dblclick", (e) => {
    const char = (e.target as HTMLElement).closest<HTMLElement>(".char[data-cp]");
    if (char) copyChar(char.dataset.cp);
  });
  detail.addEventListener("change", (e) => {
    const target = e.target as HTMLInputElement;
    if (target.id === "face-select") {
      state.faceId = target.value;
      state.selectedChar = null;
      renderDetail();
      if (designActive()) refreshDesignFaces();
    }
    if (target.hasAttribute("data-outline-points")) {
      state.showPoints = target.checked;
      renderDetail();
    }
  });
  detail.addEventListener("input", (e) => {
    const target = e.target as HTMLInputElement;
    if (target.id === "glyph-search") {
      state.glyphSearch = target.value;
      state.selectedChar = null;
      renderDetail();
      const input = $<HTMLInputElement>("#glyph-search");
      input.focus();
      input.setSelectionRange(input.value.length, input.value.length);
      return;
    }
    if (!target.dataset.axis) return;
    state.axes.set(target.dataset.axis, +target.value);
    const fam = familyByKey(state.selected);
    const details = fam && state.details.get(currentFace(fam).id);
    if (!details) return;
    // Update in place so the slider keeps focus while dragging.
    const css = details.axes.map((a) => `'${cssTag(a.tag)}' ${state.axes.get(a.tag) ?? a.default}`).join(", ");
    detail.querySelector<HTMLElement>(".feature-preview")!.style.fontVariationSettings = css;
    target.nextElementSibling!.textContent = String(Math.round(+target.value * 10) / 10);
  });

  // One redraw per frame: typing never waits behind the list.
  let searchFrame = 0;
  $<HTMLInputElement>("#search").addEventListener("input", (e) => {
    state.search = (e.target as HTMLInputElement).value;
    searchFrame ||= requestAnimationFrame(() => {
      searchFrame = 0;
      renderList();
    });
  });
  $<HTMLInputElement>("#preview-text").addEventListener("input", (e) => {
    state.previewText = (e.target as HTMLInputElement).value;
    settings.previewText = state.previewText;
    refreshPreviews();
  });
  $<HTMLInputElement>("#preview-size").addEventListener("input", (e) => setPreviewSize(+(e.target as HTMLInputElement).value));
  const sizeField = $<HTMLInputElement>("#preview-size-value");
  sizeField.addEventListener("input", () => {
    const size = sizeField.valueAsNumber;
    if (size >= PREVIEW_MIN && size <= PREVIEW_MAX) setPreviewSize(size);
  });
  sizeField.addEventListener("change", () => {
    setPreviewSize(sizeField.valueAsNumber || state.previewSize);
    sizeField.value = String(state.previewSize);
  });
  $("#preview-texts-button").addEventListener("click", (e) =>
    menuBelow(
      e.currentTarget as HTMLElement,
      previewTexts().map(({ label, text }) => ({
        label: `${state.previewText === text ? "✓" : "  "} ${label}`,
        action: () => setPreviewText(text),
      })),
    ),
  );
  $("#wrap-button").addEventListener("click", () => {
    settings.previewWrap = !settings.previewWrap;
    renderList();
  });

  $("#design-button").addEventListener("click", (e) => onDesignButton(e.currentTarget as HTMLElement));
  // With one application a click previews at once: the documents are on the right click.
  $("#design-button").addEventListener("contextmenu", (e) => {
    e.preventDefault();
    if (documentReports.length) menuBelow(e.currentTarget as HTMLElement, documentMenu());
  });
  $("#design-bar").addEventListener("click", (e) => {
    const action = (e.target as HTMLElement).closest<HTMLElement>("[data-design]")?.dataset.design;
    if (action === "close") closeDesign();
    else if (action === "refresh") requestSelection(state.design!.client);
    else if (action === "apply" && state.selected) applyToDesign(state.selected);
    else if (action === "artboard" || action === "area" || action === "text") {
      store("designFrame", action);
      renderList();
    }
  });

  $("#import-button").addEventListener("click", (e) =>
    menuBelow(e.currentTarget as HTMLElement, [
      { label: t("Font files…"), action: () => importDialog() },
      { label: t("Folder…"), action: () => importDialog(true) },
    ]),
  );

  // View and inspector toggles in the toolbar.
  const syncToolbar = () =>
    document.querySelectorAll<HTMLElement>("[data-view]").forEach((b) => b.classList.toggle("on", b.dataset.view === settings.view));
  syncToolbar();
  document.querySelectorAll<HTMLElement>("[data-view]").forEach((b) =>
    b.addEventListener("click", () => {
      settings.view = b.dataset.view === "rows" ? "rows" : "grid";
      syncToolbar();
      renderList();
    }),
  );
  $("#inspector-button").addEventListener("click", () => {
    settings.inspector = !settings.inspector;
    // The pane needs something to show: with no selection, open the first family.
    if (settings.inspector && !state.selected) {
      const first = visibleFamilies()[0];
      if (first) return selectFamily(first.key);
    }
    renderDetail();
  });

  // Resizable sidebar and detail pane, remembered between launches.
  const appEl = document.querySelector<HTMLElement>(".app")!;
  const bounds = { sidebar: [180, 420], detail: [320, 900] } as const;
  const setWidth = (which: "sidebar" | "detail", px: number) => {
    const [lo, hi] = bounds[which];
    const max = which === "detail" ? Math.min(hi, window.innerWidth - 236 - 300) : hi;
    const w = Math.round(Math.max(lo, Math.min(max, px)));
    appEl.style.setProperty(`--${which}-w`, `${w}px`);
    return w;
  };
  for (const which of ["sidebar", "detail"] as const) {
    const saved = Number(stored(`${which}Width`, ""));
    if (saved) setWidth(which, saved);
    const handle = $(`#resize-${which}`);
    handle.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      handle.setPointerCapture(e.pointerId);
      handle.classList.add("dragging");
      document.body.classList.add("resizing");
      let width = 0;
      const move = (ev: PointerEvent) => {
        width = setWidth(which, which === "sidebar" ? ev.clientX : window.innerWidth - ev.clientX);
      };
      const up = () => {
        handle.classList.remove("dragging");
        document.body.classList.remove("resizing");
        handle.removeEventListener("pointermove", move);
        handle.removeEventListener("pointerup", up);
        handle.removeEventListener("pointercancel", up);
        if (width) store(`${which}Width`, String(width));
      };
      handle.addEventListener("pointermove", move);
      handle.addEventListener("pointerup", up);
      handle.addEventListener("pointercancel", up);
    });
    handle.addEventListener("dblclick", () => {
      appEl.style.removeProperty(`--${which}-w`);
      store(`${which}Width`, "");
    });
  }

  const settingsDialog = $<HTMLDialogElement>("#settings-dialog");
  const showSettingsTab = (tab: string) => {
    settingsDialog.querySelectorAll<HTMLElement>("[data-settings-tab]").forEach((b) => {
      b.classList.toggle("on", b.dataset.settingsTab === tab);
      if (b.dataset.settingsTab === tab) $("#settings-title").textContent = b.textContent!.trim();
    });
    settingsDialog.querySelectorAll<HTMLElement>("[data-settings-page]").forEach((page) => (page.hidden = page.dataset.settingsPage !== tab));
  };
  const syncSettings = () => {
    $<HTMLSelectElement>("#setting-language").value = settings.language;
    const shared = !!state.lib?.sharedBy;
    $<HTMLInputElement>("#setting-copy").checked = shared || settings.copyOnImport;
    $<HTMLInputElement>("#setting-copy").disabled = shared;
    $<HTMLInputElement>("#setting-folders").checked = settings.folderCollections;
    $("#copy-forced").hidden = !shared;
    $<HTMLInputElement>("#setting-inspector").checked = settings.inspector;
    $<HTMLInputElement>("#setting-updates").checked = settings.updateCheck;
    renderUpdateStatus();
    $("#library-path").textContent = state.lib?.root ?? "";
    $<HTMLInputElement>("#setting-google").checked = settings.google;
    $<HTMLInputElement>("#setting-google-cjk").checked = settings.googleCjk;
    $<HTMLSelectElement>("#setting-font-format").value = settings.fontFormat;
    $<HTMLInputElement>("#setting-block-web").checked = settings.blockWebFonts;
    $<HTMLInputElement>("#setting-plugins").checked = settings.plugins;
    $<HTMLInputElement>("#setting-plugins-google").checked = settings.pluginsGoogle;
    $<HTMLInputElement>("#setting-plugins-google").disabled = !settings.plugins;
    $<HTMLInputElement>("#setting-plugins-family").checked = settings.pluginsFamily;
    $<HTMLInputElement>("#setting-plugins-family").disabled = !settings.plugins;
    $<HTMLInputElement>("#setting-tray").checked = settings.trayKeep;
    api.autostartGet().then(
      (on) => ($<HTMLInputElement>("#setting-autostart").checked = on),
      () => {},
    );
    $<HTMLInputElement>("#setting-global").checked = !!settings.globalShortcut;
    $<HTMLButtonElement>("#setting-global-key").disabled = !settings.globalShortcut;
    $<HTMLElement>("#setting-global-key").textContent = settings.globalShortcut
      ? displayAccelerator(settings.globalShortcut, /Mac/.test(navigator.userAgent))
      : t("Off");
    $<HTMLInputElement>("#setting-plugins-ask").checked = settings.pluginsAsk;
    $<HTMLInputElement>("#setting-plugins-ask").disabled = !settings.plugins;
    markManaged();
    api.pluginApiStatus().then(showPluginStatus, () => showPluginStatus(null));
    renderPluginList();
    configureHosts();
    pluginMessage("");
    syncGoogleStatus();
    settingsDialog
      .querySelectorAll<HTMLElement>("[data-theme-choice]")
      .forEach((b) => b.classList.toggle("on", b.dataset.themeChoice === settings.theme));
  };
  $("#settings-button").addEventListener("click", () => {
    syncSettings();
    showSettingsTab("general");
    settingsDialog.showModal();
  });
  settingsDialog.addEventListener("click", (e) => {
    const target = e.target as HTMLElement;
    const tab = target.closest<HTMLElement>("[data-settings-tab]");
    if (tab) return showSettingsTab(tab.dataset.settingsTab!);
    const theme = target.closest<HTMLElement>("[data-theme-choice]");
    if (theme) {
      settings.theme = theme.dataset.themeChoice as Theme;
      applyTheme();
      syncSettings();
      // The backing of a design preview depends on the theme.
      if (designActive()) renderList();
    }
  });
  // Each language under its own name, whatever the language of the interface.
  const languageSelect = $<HTMLSelectElement>("#setting-language");
  for (const { code, name, ready } of LOCALES) if (ready || code === settings.language) languageSelect.append(new Option(name, code));
  $<HTMLSelectElement>("#setting-language").addEventListener("change", async (e) => {
    settings.language = (e.target as HTMLSelectElement).value as Language;
    await applyLanguage();
    configureMenu();
    syncSettings();
    showSettingsTab(settingsDialog.querySelector<HTMLElement>("[data-settings-tab].on")?.dataset.settingsTab ?? "general");
    syncGoogleStatus();
    render();
  });
  $<HTMLInputElement>("#setting-copy").addEventListener("change", (e) => {
    settings.copyOnImport = (e.target as HTMLInputElement).checked;
  });
  $<HTMLInputElement>("#setting-folders").addEventListener("change", (e) => {
    settings.folderCollections = (e.target as HTMLInputElement).checked;
  });
  $<HTMLInputElement>("#setting-inspector").addEventListener("change", (e) => {
    settings.inspector = (e.target as HTMLInputElement).checked;
    renderDetail();
  });
  $<HTMLInputElement>("#setting-updates").addEventListener("change", (e) => {
    settings.updateCheck = (e.target as HTMLInputElement).checked;
  });
  $("#update-check").addEventListener("click", () => {
    settings.updateSkipped = "";
    checkForUpdate(true);
  });
  $("#update-install").addEventListener("click", installUpdate);
  $("#update-notes").addEventListener("click", () => {
    if (available) openUrl(`${RELEASES_URL}/tag/v${available.version}`).catch((e) => toast(String(e), true));
  });
  $("#update-later").addEventListener("click", () => {
    if (available) settings.updateSkipped = available.version;
    $("#update-banner").hidden = true;
  });
  $<HTMLInputElement>("#setting-google").addEventListener("change", (e) => {
    settings.google = (e.target as HTMLInputElement).checked;
    if (!settings.google && isGoogle()) state.sidebar = "all";
    if (!settings.google && state.selected?.startsWith("g:")) state.selected = null;
    render();
  });
  $<HTMLInputElement>("#setting-google-cjk").addEventListener("change", (e) => {
    settings.googleCjk = (e.target as HTMLInputElement).checked;
    render();
  });
  $("#google-refresh").addEventListener("click", () => loadGoogle(true));
  $("#google-update-all").addEventListener("click", () => void googleUpdateAll());
  $<HTMLInputElement>("#setting-plugins").addEventListener("change", (e) => {
    settings.plugins = (e.target as HTMLInputElement).checked;
    $<HTMLInputElement>("#setting-plugins-google").disabled = !settings.plugins;
    $<HTMLInputElement>("#setting-plugins-family").disabled = !settings.plugins;
    $<HTMLInputElement>("#setting-plugins-ask").disabled = !settings.plugins;
    configurePlugins();
  });
  $("#plugin-list").addEventListener("click", (e) => {
    const button = (e.target as HTMLElement).closest<HTMLButtonElement>("button");
    if (button?.dataset.pluginInstall) installPlugin(button.dataset.pluginInstall, button);
    else if (button?.dataset.pluginRemove) removePlugin(button.dataset.pluginRemove, button);
  });
  $<HTMLSelectElement>("#setting-font-format").addEventListener("change", (e) => {
    settings.fontFormat = (e.target as HTMLSelectElement).value as "any" | "otf" | "ttf";
    configureFonts();
  });
  $<HTMLInputElement>("#setting-block-web").addEventListener("change", (e) => {
    settings.blockWebFonts = (e.target as HTMLInputElement).checked;
    configureFonts();
  });
  $<HTMLInputElement>("#setting-plugins-google").addEventListener("change", (e) => {
    settings.pluginsGoogle = (e.target as HTMLInputElement).checked;
    configurePlugins();
  });
  $<HTMLInputElement>("#setting-plugins-family").addEventListener("change", (e) => {
    settings.pluginsFamily = (e.target as HTMLInputElement).checked;
    configurePlugins();
  });
  $("#host-list").addEventListener("change", (e) => {
    const box = e.target as HTMLInputElement;
    const name = box.dataset.host;
    if (!name) return;
    const others = settings.scriptedHosts.filter((n) => n !== name);
    settings.scriptedHosts = box.checked ? [...others, name] : others;
    configureHosts();
  });
  $<HTMLInputElement>("#setting-plugins-ask").addEventListener("change", (e) => {
    settings.pluginsAsk = (e.target as HTMLInputElement).checked;
    configurePlugins();
  });
  $<HTMLInputElement>("#setting-tray").addEventListener("change", (e) => {
    settings.trayKeep = (e.target as HTMLInputElement).checked;
    void configureTray();
  });
  $<HTMLInputElement>("#setting-autostart").addEventListener("change", async (e) => {
    const box = e.target as HTMLInputElement;
    try {
      await api.autostartSet(box.checked);
    } catch (err) {
      box.checked = !box.checked;
      toast(String(err), true);
    }
  });
  $("#migrate-open").addEventListener("click", () => void showMigration());
  $("#migrate-close").addEventListener("click", () => $<HTMLDialogElement>("#migrate-dialog").close());
  $("#migrate-folder").addEventListener("click", async () => {
    const picked = await open({ directory: true, multiple: false }).catch(() => null);
    if (!picked) return;
    $<HTMLDialogElement>("#migrate-dialog").close();
    void importPaths([picked as string], true);
  });
  $("#shortcuts-open").addEventListener("click", showShortcuts);
  $("#shortcuts-close").addEventListener("click", () => $<HTMLDialogElement>("#shortcuts-dialog").close());
  const globalKey = $<HTMLButtonElement>("#setting-global-key");
  const globalOn = $<HTMLInputElement>("#setting-global");
  globalOn.addEventListener("change", async () => {
    const ok = await configureGlobalShortcut(globalOn.checked ? DEFAULT_GLOBAL : "");
    if (!ok) globalOn.checked = !globalOn.checked;
    globalKey.disabled = !globalOn.checked;
  });
  globalKey.addEventListener("click", () => {
    globalKey.textContent = t("Press the keys…");
    // The one in force would be taken by the system before the window hears it: it is let go meanwhile.
    void api.globalShortcutSet(null).catch(() => {
      /* nothing was registered */
    });
    const capture = async (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return stop();
      const combo = accelerator(e);
      if (!combo) return;
      window.removeEventListener("keydown", capture, true);
      settingsDialog.removeEventListener("close", stop);
      await configureGlobalShortcut(combo);
      void configureGlobalShortcut();
    };
    // Escape, or the dialog closing, gives the previous shortcut back.
    const stop = () => {
      window.removeEventListener("keydown", capture, true);
      settingsDialog.removeEventListener("close", stop);
      void configureGlobalShortcut();
    };
    window.addEventListener("keydown", capture, true);
    settingsDialog.addEventListener("close", stop);
  });
  $("#reveal-library").addEventListener("click", () => {
    if (state.lib) revealItemInDir(state.lib.root).catch((e) => toast(String(e), true));
  });
  $("#deactivate-all").addEventListener("click", () => {
    settingsDialog.close();
    run(api.deactivateAll());
  });

  document.addEventListener("click", (e) => {
    const target = e.target as HTMLElement;
    target.closest("[data-close]")?.closest("dialog")?.close("cancel");
    if (!target.closest("#menu, #library-button, #import-button, #sort-button, #preview-texts-button, #design-button, #new-tag, [data-action='more'], [data-action='tags'], [data-insights='select']")) hideMenu();
  });
  // Back and Forward: ⌘[ and ⌘] on a Mac, Alt with the arrows elsewhere, the side buttons of a mouse.
  $("#back-button").addEventListener("click", () => goHistory(-1));
  $("#forward-button").addEventListener("click", () => goHistory(1));
  window.addEventListener("mouseup", (e) => {
    if (e.button !== 3 && e.button !== 4) return;
    e.preventDefault();
    goHistory(e.button === 3 ? -1 : 1);
  });
  document.addEventListener("keydown", (e) => {
    const typing = (e.target as HTMLElement).closest("input, select, textarea, [contenteditable], dialog");
    const mac = /Mac/.test(navigator.userAgent);
    const shortcut = find(e, mac);
    if (shortcut && (shortcut.typing || !typing)) {
      e.preventDefault();
      runShortcut(shortcut.id);
      return;
    }
    if (e.key === "Escape") {
      if (!$("#menu").hidden) hideMenu();
      else if (!typing && state.compare) closeCompare();
      else if (!typing && state.navPicked.size) {
        state.navPicked = new Set();
        render();
      }
      else if (!typing && state.picked.size) selectFamily(state.selected);
      else if (!typing && designActive()) closeDesign();
      else if (!typing && state.selected) selectFamily(null);
    }
  });

  // Files dropped from the OS file manager.
  const overlay = $("#drop-overlay");
  Promise.resolve()
    .then(() =>
      getCurrentWebview().onDragDropEvent((event) => {
        const p = event.payload;
        if (p.type === "enter") overlay.hidden = !p.paths.length;
        else if (p.type === "leave") overlay.hidden = true;
        else if (p.type === "drop") {
          overlay.hidden = true;
          importPaths(p.paths);
        }
      }),
    )
    .catch(() => {
      /* not running inside Tauri */
    });
}

function copyChar(cp: string | undefined) {
  if (!cp) return;
  navigator.clipboard.writeText(String.fromCodePoint(+cp)).then(
    () => toast(t("Character copied")),
    () => toast(t("Copy failed"), true),
  );
}

/** Hands the icon of the menu bar, with its texts, to the backend. */
async function configureTray() {
  try {
    await api.trayConfig(settings.trayKeep, {
      show: t("Show Typeshelf"),
      deactivate: t("Deactivate temporary fonts"),
      quit: t("Quit Typeshelf"),
      temporary: t("{n} temporary fonts", { n: "{n}" }),
    });
  } catch (e) {
    toast(String(e), true);
  }
}

/** The welcome guide: a few steps, shown once to someone who has not brought fonts in yet. */
const GUIDE_STEPS = 4;
let guideStep = 0;

async function renderGuidePlugins() {
  const list = $("#guide-plugins");
  const plugins = await api.pluginsList().catch(() => [] as PluginInstallState[]);
  const found = plugins.filter((p) => p.appFound && p.state !== "installed");
  list.innerHTML = found.length
    ? found
        .map(
          (p) => `<div class="plugin-item">${pluginBadge(p.id)}<div class="plugin-text"><strong>${esc(p.name)}</strong></div>
            <div class="plugin-actions"><button type="button" data-guide-install="${esc(p.id)}">${esc(t("Install"))}</button></div></div>`,
        )
        .join("")
    : `<p class="hint">${esc(plugins.some((p) => p.state === "installed") ? t("The plugins of your applications are installed.") : t("No design application found. You can install plugins later in Settings."))}</p>`;
}

function showGuideStep(step: number) {
  guideStep = Math.max(0, Math.min(GUIDE_STEPS - 1, step));
  document.querySelectorAll<HTMLElement>("[data-guide]").forEach((s) => (s.hidden = Number(s.dataset.guide) !== guideStep));
  $("#guide-dots").textContent = Array.from({ length: GUIDE_STEPS }, (_, i) => (i === guideStep ? "●" : "○")).join("");
  $<HTMLButtonElement>("#guide-back").hidden = guideStep === 0;
  $("#guide-next").textContent = guideStep === GUIDE_STEPS - 1 ? t("Done") : t("Next");
  $("#guide-skip").hidden = guideStep === GUIDE_STEPS - 1;
  if (guideStep === 1) void renderGuidePlugins();
  if (guideStep === 0) void highlightMigration();
}

/** When another font manager left its fonts on this computer, importing from it comes first. */
async function highlightMigration() {
  const found = (await api.migrationSources().catch(() => [])).length > 0;
  $("#guide-migrate").classList.toggle("primary", found);
}

async function showGuide() {
  const dialog = $<HTMLDialogElement>("#guide-dialog");
  $<HTMLInputElement>("#guide-plugins-on").checked = settings.plugins;
  $<HTMLInputElement>("#guide-plugins-google").checked = settings.pluginsGoogle;
  $<HTMLInputElement>("#guide-google").checked = settings.google;
  $<HTMLInputElement>("#guide-tray").checked = settings.trayKeep;
  api.autostartGet().then(
    (on) => ($<HTMLInputElement>("#guide-autostart").checked = on),
    () => {},
  );
  showGuideStep(0);
  if (!dialog.open) dialog.showModal();
}

function wireGuide() {
  const dialog = $<HTMLDialogElement>("#guide-dialog");
  const finish = () => {
    settings.onboarded = true;
    dialog.close();
  };
  $("#guide-next").addEventListener("click", () => (guideStep === GUIDE_STEPS - 1 ? finish() : showGuideStep(guideStep + 1)));
  $("#guide-back").addEventListener("click", () => showGuideStep(guideStep - 1));
  $("#guide-skip").addEventListener("click", finish);
  dialog.addEventListener("cancel", () => (settings.onboarded = true));
  $("#guide-files").addEventListener("click", () => void importDialog());
  $("#guide-folder").addEventListener("click", () => void importDialog(true));
  $("#guide-migrate").addEventListener("click", () => void showMigration());
  $("#guide-open").addEventListener("click", () => {
    $<HTMLDialogElement>("#settings-dialog").close();
    void showGuide();
  });
  $("#guide-plugins").addEventListener("click", async (e) => {
    const button = (e.target as HTMLElement).closest<HTMLButtonElement>("[data-guide-install]");
    if (!button) return;
    button.disabled = true;
    try {
      const outcome = await api.pluginInstall(button.dataset.guideInstall!);
      toast(t("{name} plugin installed.", { name: outcome.plugin.name }));
    } catch (err) {
      toast(String(err), true);
    }
    void renderGuidePlugins();
  });
  const check = (id: string, apply: (on: boolean) => void) =>
    $<HTMLInputElement>(id).addEventListener("change", (e) => apply((e.target as HTMLInputElement).checked));
  check("#guide-plugins-on", (on) => {
    settings.plugins = on;
    configurePlugins();
  });
  check("#guide-plugins-google", (on) => {
    settings.pluginsGoogle = on;
    configurePlugins();
  });
  check("#guide-google", (on) => {
    settings.google = on;
  });
  check("#guide-tray", (on) => {
    settings.trayKeep = on;
    void configureTray();
  });
  $<HTMLInputElement>("#guide-autostart").addEventListener("change", async (e) => {
    const box = e.target as HTMLInputElement;
    try {
      await api.autostartSet(box.checked);
    } catch (err) {
      box.checked = !box.checked;
      toast(String(err), true);
    }
  });
}

/** The dialog that imports the fonts another manager kept. */
async function showMigration() {
  const dialog = $<HTMLDialogElement>("#migrate-dialog");
  const list = $("#migrate-list");
  list.innerHTML = `<p class="hint">${esc(t("Looking…"))}</p>`;
  if (!dialog.open) dialog.showModal();
  const sources: MigrationSource[] = await api.migrationSources().catch(() => []);
  list.innerHTML = sources.length
    ? sources
        .map(
          (s, i) => `<div class="migrate-item">
            <div class="plugin-text"><strong>${esc(s.name)}</strong>
              <span class="hint">${esc(tn(s.fonts, "{n} font file", "{n} font files"))}${s.more ? "+" : ""} · ${esc(s.path)}</span></div>
            <button type="button" data-migrate="${i}">${esc(t("Import"))}</button>
          </div>`,
        )
        .join("")
    : `<p class="hint">${esc(t("No other font manager found. Choose the folder where it keeps its fonts."))}</p>`;
  list.onclick = (e) => {
    const index = (e.target as HTMLElement).closest<HTMLElement>("[data-migrate]")?.dataset.migrate;
    if (index === undefined) return;
    dialog.close();
    void importPaths([sources[+index].path], true);
  };
}

/** The families a keyboard action reaches: the ticked ones, else the selected one. */
function actionTargets(): Family[] {
  const picked = pickedFamilies();
  if (picked.length) return picked;
  const one = state.selected && !state.selected.startsWith("g:") ? familyByKey(state.selected) : null;
  return one ? [one] : [];
}

function runShortcut(id: string) {
  const click = (selector: string) => $<HTMLElement>(selector).click();
  const targets = actionTargets();
  const needs = (n = 1) => {
    if (targets.length >= n) return true;
    toast(n > 1 ? t("Select at least two families first.") : t("Select a family first."));
    return false;
  };
  switch (id) {
    case "toggle": {
      if (!needs()) return;
      const own = targets.filter((f) => !f.system && f.paths.length);
      if (!own.length) return void toast(t("System fonts are always active."));
      void setScope(own, own.every((f) => activation(f) !== "inactive") ? "none" : "persistent");
      return;
    }
    case "star":
      if (needs()) void setStarredAll(targets, !targets.every((f) => f.starred));
      return;
    case "reveal": {
      const path = targets[0]?.paths[0];
      if (!needs()) return;
      if (path) revealItemInDir(path).catch((e) => toast(String(e), true));
      return;
    }
    case "remove": {
      if (!needs()) return;
      const kept = targets.filter((f) => f.inLibrary);
      if (kept.length) void removeFamilies(kept);
      return;
    }
    case "compare":
      if (needs(2)) openCompare(targets);
      return;
    case "inspector":
      return click("#inspector-button");
    case "grid":
    case "rows":
      return click(`[data-view="${id}"]`);
    case "bigger":
      return setPreviewSize(state.previewSize * 1.15 + 1);
    case "smaller":
      return setPreviewSize(state.previewSize / 1.15 - 1);
    case "search":
      return $<HTMLInputElement>("#search").focus();
    case "back":
      return goHistory(-1);
    case "forward":
      return goHistory(1);
    case "import":
      return void importDialog();
    case "collection":
      return void newCollection();
    case "settings":
      return click("#settings-button");
    case "shortcuts":
      return showShortcuts();
  }
}

/** The list of keyboard shortcuts, grouped. */
function showShortcuts() {
  const mac = /Mac/.test(navigator.userAgent);
  const groups = [...new Set(SHORTCUTS.map((s) => s.group))];
  $("#shortcuts-list").innerHTML = groups
    .map(
      (g) => `<h3>${esc(t(g))}</h3>` +
        SHORTCUTS.filter((s) => s.group === g)
          .map((s) => `<div class="shortcut-row"><span>${esc(t(s.label))}</span><kbd>${esc(display(s.keys, mac))}</kbd></div>`)
          .join(""),
    )
    .join("");
  const dialog = $<HTMLDialogElement>("#shortcuts-dialog");
  if (!dialog.open) dialog.showModal();
}

const DEFAULT_GLOBAL = "CommandOrControl+Alt+T";

/** Hands the global shortcut (the one that brings Typeshelf forward) to the backend. */
async function configureGlobalShortcut(value = settings.globalShortcut) {
  const button = document.querySelector<HTMLElement>("#setting-global-key");
  try {
    await api.globalShortcutSet(value || null);
    settings.globalShortcut = value;
    if (button) button.textContent = value ? displayAccelerator(value, /Mac/.test(navigator.userAgent)) : t("Off");
    return true;
  } catch (e) {
    toast(t("This shortcut cannot be used: {error}", { error: String(e) }), true);
    return false;
  }
}

async function importDialog(directory = false) {
  const picked = await open({
    multiple: true,
    directory,
    title: directory ? t("Import a folder of fonts") : t("Import fonts"),
    filters: directory ? undefined : [{ name: t("Fonts"), extensions: ["ttf", "otf", "ttc", "otc", "dfont", "suit", "pfb", "pfa"] }],
  });
  const paths = picked === null ? [] : Array.isArray(picked) ? picked : [picked];
  importPaths(paths);
}

async function start() {
  // `npm run dev` opened in a plain browser: use demo data instead of the Rust backend.
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) await import("./dev/mock");
  managed = await api.managedSettings().catch(() => ({}));
  applyTheme();
  await applyLanguage();
  state.previewText = settings.previewText;
  state.previewSize = settings.previewSize;
  $<HTMLInputElement>("#preview-text").value = state.previewText;
  $<HTMLInputElement>("#preview-size").value = String(state.previewSize);
  $<HTMLInputElement>("#preview-size-value").value = String(state.previewSize);
  // Room for the macOS window buttons drawn over the sidebar (overlay title bar).
  if (/Mac/.test(navigator.userAgent)) document.documentElement.classList.add("mac");
  hydrateIcons();
  wire();
  wireGuide();
  // A library made before the language was known (or in English) gets its default names translated once.
  await api.localizeDefaults(defaultNames()).catch(() => 0);
  await reload();
  // Someone whose library already holds fonts does not need the guide.
  if (!settings.onboarded) {
    if (state.families.some((f) => f.inLibrary)) settings.onboarded = true;
    else void showGuide();
  }
  loadSystemFonts();
  configureFonts();
  configurePlugins();
  configureHosts();
  void configureTray();
  configureMenu();
  listen<string>("menu-action", (e) => runShortcut(e.payload)).catch(() => {
    /* not running inside Tauri */
  });
  void configureGlobalShortcut();
  listen("focus-search", () => $<HTMLInputElement>("#search").focus()).catch(() => {
    /* not running inside Tauri */
  });
  // Not right at the start: the library and the plugins come first.
  window.setTimeout(maybeCheckForUpdate, 10_000);
  // Plugins come and go with their application: the button follows.
  refreshDesignApps();
  window.setInterval(() => document.visibilityState === "visible" && refreshDesignApps(), 2000);
  listen("open-library", () => openPending()).catch(() => {
    /* not running inside Tauri */
  });
  openPending().catch((e) => toast(String(e), true));
  // Fonts and folders dropped on the Dock icon, or opened with Typeshelf.
  const importOpened = () => api.takePendingImport().then(importPaths, (e) => toast(String(e), true));
  listen("import-paths", importOpened).catch(() => {
    /* not running inside Tauri */
  });
  importOpened();
  listen("library-changed", reloadSoon).catch(() => {
    /* not running inside Tauri */
  });
  // Coming back to the window is when changes made elsewhere are expected.
  window.addEventListener("focus", () => {
    api.syncLibrary().then(
      (changed) => changed && reloadSoon(),
      (e) => toast(String(e), true),
    );
  });
  listen<DocumentChange>("document-fonts", (e) => onDocumentChange(e.payload)).catch(() => {
    /* not running inside Tauri */
  });
  api.documentReports().then(
    (reports) => (documentReports = reports),
    () => {
      /* not running inside Tauri */
    },
  );
  $("#document-fonts").addEventListener("click", (e) => {
    const name = (e.target as HTMLElement).closest<HTMLElement>("[data-activate]")?.dataset.activate;
    if (name) return void activateDocumentFonts([name]);
    const family = (e.target as HTMLElement).closest<HTMLElement>("[data-family]")?.dataset.family;
    if (!family) return;
    $<HTMLDialogElement>("#document-dialog").close();
    showInLibrary(family);
  });
  $("#document-activate-all").addEventListener("click", () => {
    const report = documentReports.find((r) => shownDocument && reportKey(r) === reportKey(shownDocument));
    if (report) void activateDocumentFonts(toActivate(report).map((f) => f.name));
  });
  $("#document-copy-missing").addEventListener("click", () => {
    const report = documentReports.find((r) => shownDocument && reportKey(r) === reportKey(shownDocument));
    const names = report ? missingNames(report) : [];
    navigator.clipboard.writeText(names.join("\n")).then(
      () => toast(tn(names.length, "{n} name copied", "{n} names copied")),
      () => toast(t("Could not copy."), true),
    );
  });
  listen<BridgeResult>("bridge-result", (e) => onBridgeResult(e.payload)).catch(() => {
    /* not running inside Tauri */
  });
}

start();
