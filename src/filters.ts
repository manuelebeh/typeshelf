import type { Face, Traits } from "./api";

/** The list filters and the smart sets built from them. No DOM: the interface is in main.ts. */

export type Status = "any" | "active" | "temporary" | "inactive";
export type Source = "any" | "system" | "library";
export type Range = [number, number];

export interface Filter {
  status: Status;
  source: Source;
  classes: Set<string>;
  variable: boolean;
  mono: boolean;
  italic: boolean;
  /** usWeightClass; a bound sitting on the end of the scale is open (a 950 passes "up to 900"). */
  weight: Range;
  /** usWidthClass. */
  width: Range;
  /** OpenType tags the family must all offer. */
  features: Set<string>;
  /** Finer classes (didone, humanist…): any of them. */
  subclasses: Set<string>;
  /** low, regular or high: any of them. */
  xHeight: Set<string>;
  contrast: Set<string>;
  /** lining, oldstyle, tabular: the family must offer all of them. */
  figures: Set<string>;
  /** upright, italic, backslant: any of them. */
  slant: Set<string>;
  /** Scripts the family must all cover. */
  scripts: Set<string>;
  /** ttf, otf, ttc, otc: any of them. */
  formats: Set<string>;
  /** truetype, cff, cff2: any of them. */
  technologies: Set<string>;
  /** Number of styles; a bound at the end of the scale is open. */
  styles: Range;
  /** Ids of tags: any of them. */
  tags: Set<string>;
}

/** The sets of a filter, by name: what `toggle` and the serialization walk through. */
export const SET_FILTERS = [
  "classes",
  "features",
  "subclasses",
  "xHeight",
  "contrast",
  "figures",
  "slant",
  "scripts",
  "formats",
  "technologies",
  "tags",
] as const;
export type SetFilter = (typeof SET_FILTERS)[number];

export const WEIGHT_SCALE: Range = [100, 900];
export const WIDTH_SCALE: Range = [1, 9];
export const STYLES_SCALE: Range = [1, 20];
export const STYLES_PRESETS = { single: [1, 1], few: [2, 6], many: [7, 20] } satisfies Record<string, Range>;

/** The finer classes, by the broad class they belong to. */
export const SUBCLASSES: Record<string, string[]> = {
  serif: ["didone", "transitional", "oldstyle"],
  sans: ["geometric", "humanist", "neo-grotesque"],
  script: ["formal", "calligraphic", "handwritten"],
  display: ["blackletter", "ornamental", "distressed"],
};

/** Where "low" and "high" start: x-height over cap height, then thickest over thinnest stroke. */
export const X_HEIGHT_LEVELS: Range = [0.66, 0.74];
export const CONTRAST_LEVELS: Range = [1.5, 3];

/** low below the first bound, high above the second, regular between. */
export const level = (value: number, [low, high]: Range): "low" | "regular" | "high" =>
  value < low ? "low" : value > high ? "high" : "regular";

export const WEIGHT_PRESETS = { light: [100, 300], regular: [400, 500], bold: [600, 900] } satisfies Record<string, Range>;
export const WIDTH_PRESETS = { narrow: [1, 4], normal: [5, 5], wide: [6, 9] } satisfies Record<string, Range>;

export const sameRange = (a: Range, b: Range) => a[0] === b[0] && a[1] === b[1];

export const emptyFilter = (): Filter => ({
  status: "any",
  source: "any",
  classes: new Set(),
  variable: false,
  mono: false,
  italic: false,
  weight: [...WEIGHT_SCALE],
  width: [...WIDTH_SCALE],
  features: new Set(),
  subclasses: new Set(),
  xHeight: new Set(),
  contrast: new Set(),
  figures: new Set(),
  slant: new Set(),
  scripts: new Set(),
  formats: new Set(),
  technologies: new Set(),
  styles: [...STYLES_SCALE],
  tags: new Set(),
});

export const filterCount = (f: Filter): number =>
  Number(f.status !== "any") +
  Number(f.source !== "any") +
  f.classes.size +
  Number(f.variable) +
  Number(f.mono) +
  Number(f.italic) +
  Number(!sameRange(f.weight, WEIGHT_SCALE)) +
  Number(!sameRange(f.width, WIDTH_SCALE)) +
  Number(!sameRange(f.styles, STYLES_SCALE)) +
  f.features.size +
  f.subclasses.size +
  f.xHeight.size +
  f.contrast.size +
  f.figures.size +
  f.slant.size +
  f.scripts.size +
  f.formats.size +
  f.technologies.size +
  f.tags.size;

const within = (value: number, [from, to]: Range, [min, max]: Range) =>
  (from <= min || value >= from) && (to >= max || value <= to);

export interface Filtered {
  faces: Face[];
  system: boolean;
  variable: boolean;
  classification: string;
  /** Of the representative style; null when unknown. */
  subclass: string | null;
}

/** The class a face is shown under: what its file measured to, else what the library recorded. */
export const categoryOf = (face: Face): string => face.traits?.category ?? face.classification;

const anyOf = (wanted: Set<string>, value: string | null | undefined) => !wanted.size || (!!value && wanted.has(value));
const allOf = (wanted: Set<string>, have: string[] | undefined) => [...wanted].every((w) => have?.includes(w));

/** Whether a face has the measured traits a filter asks for. A face never measured has none. */
function hasTraits(f: Filter, t: Traits | null | undefined): boolean {
  if (!t) return !(f.xHeight.size || f.contrast.size || f.figures.size || f.slant.size || f.scripts.size || f.formats.size || f.technologies.size);
  return (
    anyOf(f.xHeight, t.xHeight === null ? null : level(t.xHeight, X_HEIGHT_LEVELS)) &&
    anyOf(f.contrast, t.contrast === null ? null : level(t.contrast, CONTRAST_LEVELS)) &&
    allOf(f.figures, t.figures) &&
    anyOf(f.slant, t.slant) &&
    allOf(f.scripts, t.scripts) &&
    anyOf(f.formats, t.format) &&
    anyOf(f.technologies, t.technology)
  );
}

/**
 * Weight and width must hold for the same style (so "bold + narrow" means a bold narrow one);
 * a variable font only counts with its default instance. `hasStatus` answers for activation.
 */
export function passesFilter(
  f: Filter,
  fam: Filtered,
  hasStatus: (status: Status) => boolean,
  hasTag: (id: string) => boolean = () => false,
): boolean {
  if (f.status !== "any" && !hasStatus(f.status)) return false;
  if (f.source === "system" && !fam.system) return false;
  if (f.source === "library" && fam.system) return false;
  if (f.classes.size && !f.classes.has(fam.classification)) return false;
  if (f.variable && !fam.variable) return false;
  if (f.mono && !fam.faces.some((x) => x.mono)) return false;
  if (f.italic && !fam.faces.some((x) => x.italic)) return false;
  if (!fam.faces.some((x) => within(x.weight, f.weight, WEIGHT_SCALE) && within(x.width, f.width, WIDTH_SCALE))) return false;
  for (const tag of f.features) if (!fam.faces.some((x) => x.features.includes(tag))) return false;
  if (!within(fam.faces.length, f.styles, STYLES_SCALE)) return false;
  if (f.subclasses.size && !anyOf(f.subclasses, fam.subclass)) return false;
  // Like weight and width, the measured traits must hold for one and the same style.
  if (!fam.faces.some((x) => hasTraits(f, x.traits))) return false;
  if (f.tags.size && ![...f.tags].some(hasTag)) return false;
  return true;
}

/** What the search looks into, built once per family: one line per distinct value, lowercased. */
export function searchText(faces: Face[]): string {
  const values = new Set<string>();
  for (const f of faces) for (const v of [f.family, f.style, f.psName, f.designer, f.manufacturer]) if (v) values.add(v.toLowerCase());
  return [...values].join("\n");
}

/** `text` comes from [`searchText`]. A trimmed search holds no line break, so it stays within one value. */
export function matchesSearch(text: string, search: string): boolean {
  const q = search.trim().toLowerCase();
  return !q || text.includes(q);
}

/** What a smart set remembers: where one was looking, what was typed and which filters were on. */
export interface Query {
  /** Sidebar key ("all", "col:…", "tag:…"); never another smart set. */
  scope: string;
  search: string;
  filter: Filter;
}

export const serializeQuery = ({ scope, search, filter }: Query): string =>
  JSON.stringify({
    scope,
    search: search.trim(),
    filter: {
      ...filter,
      ...Object.fromEntries(SET_FILTERS.map((name) => [name, [...filter[name]]])),
    },
  });

const oneOf = <T extends string>(value: unknown, options: readonly T[], fallback: T): T =>
  options.includes(value as T) ? (value as T) : fallback;
const strings = (value: unknown) => new Set(Array.isArray(value) ? value.filter((v): v is string => typeof v === "string") : []);
const range = (value: unknown, fallback: Range): Range =>
  Array.isArray(value) && value.length === 2 && value.every((v) => Number.isFinite(v)) ? [value[0], value[1]] : [...fallback];

/** Reads a stored query; anything missing or malformed falls back to "no condition". */
export function parseQuery(json: string): Query | null {
  try {
    const raw = JSON.parse(json);
    const f = raw?.filter ?? {};
    const scope = typeof raw?.scope === "string" && !raw.scope.startsWith("set:") ? raw.scope : "all";
    return {
      scope,
      search: typeof raw?.search === "string" ? raw.search : "",
      filter: {
        status: oneOf(f.status, ["any", "active", "temporary", "inactive"], "any"),
        source: oneOf(f.source, ["any", "system", "library"], "any"),
        classes: strings(f.classes),
        variable: f.variable === true,
        mono: f.mono === true,
        italic: f.italic === true,
        weight: range(f.weight, WEIGHT_SCALE),
        width: range(f.width, WIDTH_SCALE),
        features: strings(f.features),
        subclasses: strings(f.subclasses),
        xHeight: strings(f.xHeight),
        contrast: strings(f.contrast),
        figures: strings(f.figures),
        slant: strings(f.slant),
        scripts: strings(f.scripts),
        formats: strings(f.formats),
        technologies: strings(f.technologies),
        styles: range(f.styles, STYLES_SCALE),
        tags: strings(f.tags),
      },
    };
  } catch {
    return null;
  }
}
