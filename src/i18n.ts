import { fr } from "./locales/fr";

/** The languages of the interface, each under its own name. A language is `ready` once its texts are translated: only those are offered. */
export const LOCALES = [
  { code: "en", name: "English", ready: true },
  { code: "fr", name: "Français", ready: true },
  { code: "de", name: "Deutsch", ready: true },
  { code: "es-ES", name: "Español (España)", ready: false },
  { code: "es-419", name: "Español (Latinoamérica)", ready: false },
  { code: "it", name: "Italiano", ready: false },
  { code: "nl", name: "Nederlands", ready: false },
  { code: "pl", name: "Polski", ready: false },
  { code: "pt-BR", name: "Português (Brasil)", ready: false },
  { code: "tr", name: "Türkçe", ready: false },
  { code: "ru", name: "Русский", ready: false },
  { code: "uk", name: "Українська", ready: false },
  { code: "ja", name: "日本語", ready: false },
  { code: "ko", name: "한국어", ready: false },
  { code: "zh-Hans", name: "简体中文", ready: false },
  { code: "zh-Hant", name: "繁體中文", ready: false },
] as const;

export type Locale = (typeof LOCALES)[number]["code"];
/** "auto" follows the system language; the others force one. */
export type Language = "auto" | Locale;

type Dictionary = Record<string, string>;

/** The others are loaded when chosen: a language nobody uses costs nothing. */
const LOADERS: Partial<Record<Locale, () => Promise<Dictionary>>> = {
  de: () => import("./locales/de").then((m) => m.de),
  "es-ES": () => import("./locales/es-ES").then((m) => m.esES),
  "es-419": () => import("./locales/es-419").then((m) => m.es419),
  it: () => import("./locales/it").then((m) => m.it),
  nl: () => import("./locales/nl").then((m) => m.nl),
  pl: () => import("./locales/pl").then((m) => m.pl),
  "pt-BR": () => import("./locales/pt-BR").then((m) => m.ptBR),
  tr: () => import("./locales/tr").then((m) => m.tr),
  ru: () => import("./locales/ru").then((m) => m.ru),
  uk: () => import("./locales/uk").then((m) => m.uk),
  ja: () => import("./locales/ja").then((m) => m.ja),
  ko: () => import("./locales/ko").then((m) => m.ko),
  "zh-Hans": () => import("./locales/zh-Hans").then((m) => m.zhHans),
  "zh-Hant": () => import("./locales/zh-Hant").then((m) => m.zhHant),
};

const DICTIONARIES: Partial<Record<Locale, Dictionary>> = { en: {}, fr };

let current: Locale = "en";
let plurals = new Intl.PluralRules("en");

const isLocale = (value: string): value is Locale => LOCALES.some((l) => l.code === value);

/** Resolves a preference to a supported locale, falling back to English. */
export function resolveLocale(pref: Language, system = typeof navigator === "undefined" ? "en" : navigator.language): Locale {
  if (pref !== "auto") return isLocale(pref) ? pref : "en";
  const tag = system.toLowerCase().replace(/_/g, "-");
  const [language, ...rest] = tag.split("-");
  const guess = (): string => {
    if (language === "zh") return rest.some((p) => ["hant", "tw", "hk", "mo"].includes(p)) ? "zh-Hant" : "zh-Hans";
    // Spanish of Spain, otherwise the Latin American one.
    if (language === "es") return rest.length && rest[0] !== "es" ? "es-419" : "es-ES";
    return language === "pt" ? "pt-BR" : language;
  };
  const found = guess();
  return LOCALES.some((l) => l.code === found && l.ready) ? (found as Locale) : "en";
}

/** Sets the language, loading its texts when they are not there yet. */
export async function setLanguage(pref: Language) {
  const next = resolveLocale(pref);
  if (!DICTIONARIES[next]) {
    try {
      DICTIONARIES[next] = await LOADERS[next]!();
    } catch {
      // Not found or not loadable: English stays.
      DICTIONARIES[next] = {};
    }
  }
  current = next;
  plurals = new Intl.PluralRules(next);
  if (typeof document !== "undefined") document.documentElement.lang = current;
}

export const locale = () => current;

const DATE_LOCALES: Record<Locale, string> = {
  en: "en-US",
  fr: "fr-FR",
  de: "de-DE",
  "es-ES": "es-ES",
  "es-419": "es-419",
  it: "it-IT",
  nl: "nl-NL",
  pl: "pl-PL",
  "pt-BR": "pt-BR",
  tr: "tr-TR",
  ru: "ru-RU",
  uk: "uk-UA",
  ja: "ja-JP",
  ko: "ko-KR",
  "zh-Hans": "zh-Hans-CN",
  "zh-Hant": "zh-Hant-TW",
};

/** BCP 47 tag for dates and number formatting. */
export const dateLocale = () => DATE_LOCALES[current];

/**
 * Translates an English text. The English text is the key, so a missing translation shows English.
 * `{name}` placeholders are filled from `vars`.
 */
export function t(text: string, vars?: Record<string, string | number>): string {
  const translated = DICTIONARIES[current]?.[text] ?? text;
  return vars ? translated.replace(/\{(\w+)\}/g, (m, k) => (k in vars ? String(vars[k]) : m)) : translated;
}

/**
 * Picks the text for `n` and fills `{n}`. English gives two texts (`one`, `other`); a language with
 * more forms (Russian, Polish…) adds them under `"<other text>|<category>"` ("few", "many", "two",
 * "zero"), and falls back to the `other` text.
 */
export function tn(n: number, one: string, other: string, vars?: Record<string, string | number>): string {
  const category = plurals.select(n);
  const text = category === "one" ? one : category === "other" ? other : `${other}|${category}`;
  const known = DICTIONARIES[current] ?? {};
  // An unknown category shows the `other` text, translated.
  const key = text in known || category === "one" || category === "other" ? text : other;
  return t(key, { n, ...vars });
}

/** Marks a text for translation where it is declared; translate it with `t()` where it is shown. */
export const N_ = (text: string) => text;

/** Translates the static markup of index.html: data-i18n (text), data-i18n-html, data-i18n-attr="title,placeholder". */
export function translateStatic(root: ParentNode = document) {
  const original = (el: Element, name: string, value: string) => {
    const key = `i18n${name}`;
    const dataset = (el as HTMLElement).dataset;
    dataset[key] ??= value;
    return dataset[key]!;
  };
  root.querySelectorAll<HTMLElement>("[data-i18n]").forEach((el) => {
    el.textContent = t(original(el, "Text", el.textContent ?? ""));
  });
  root.querySelectorAll<HTMLElement>("[data-i18n-html]").forEach((el) => {
    el.innerHTML = t(original(el, "Html", el.innerHTML.trim()));
  });
  root.querySelectorAll<HTMLElement>("[data-i18n-attr]").forEach((el) => {
    for (const attr of el.dataset.i18nAttr!.split(",").map((a) => a.trim())) {
      el.setAttribute(attr, t(original(el, `Attr_${attr.trim().replace(/\W/g, "_")}`, el.getAttribute(attr) ?? "")));
    }
  });
}
