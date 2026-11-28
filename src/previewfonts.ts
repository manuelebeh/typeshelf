// The fonts of the previews: declared when first shown, and forgotten once too many are held,
// since a large library would otherwise keep every font ever scrolled past in memory.

import { fontURL } from "./api";

/** Beyond this many declared fonts, the ones used longest ago are forgotten… */
const LIMIT = 300;
/** …until this many are left, besides those still in the page. */
const KEEP = 200;
/** Fonts loaded per frame once a scroll ends, so that the list stays responsive. */
const PER_FRAME = 4;

let sheet: CSSStyleSheet | null = null;
/** Name → its @font-face rule, the one used longest ago first. */
const rules = new Map<string, CSSRule>();
let trimming = false;
let loading = 0;

const fontName = (library: string, id: string) => `ts-${library}-${id}`;

export const isDeclared = (library: string, id: string) => rules.has(fontName(library, id));

/** Declares the @font-face of a face if needed, and returns the CSS value that uses it. */
export function previewFamily(library: string, id: string): string {
  const name = fontName(library, id);
  const rule = rules.get(name);
  if (rule) {
    rules.delete(name);
    rules.set(name, rule);
  } else {
    if (!sheet) sheet = document.head.appendChild(document.createElement("style")).sheet!;
    const at = sheet.insertRule(`@font-face { font-family: "${name}"; src: url("${fontURL(library, id)}"); font-display: swap; }`, sheet.cssRules.length);
    rules.set(name, sheet.cssRules[at]);
    if (rules.size > LIMIT && !trimming) {
      trimming = true;
      // After the markup being built now is in the page.
      setTimeout(trim);
    }
  }
  // Single quotes: this value is embedded in double-quoted style="" attributes.
  return `'${name}', sans-serif`;
}

function trim() {
  trimming = false;
  const used = new Set(document.body.innerHTML.match(/ts-[\w-]+/g));
  for (const [name, rule] of rules) {
    if (rules.size <= KEEP) break;
    if (used.has(name)) continue;
    sheet!.deleteRule(Array.prototype.indexOf.call(sheet!.cssRules, rule));
    rules.delete(name);
  }
}

/** Loads the fonts of the elements marked `data-font`, the visible ones first, a few per frame. */
export function loadWaiting(root: HTMLElement, library: string, busy: () => boolean) {
  cancelAnimationFrame(loading);
  loading = requestAnimationFrame(() => {
    // A new scroll: its end calls here again.
    if (busy()) return;
    const view = root.getBoundingClientRect();
    const hidden = (el: HTMLElement) => {
      const box = el.getBoundingClientRect();
      return Number(box.bottom < view.top || box.top > view.bottom);
    };
    const waiting = [...root.querySelectorAll<HTMLElement>("[data-font]")]
      .map((el) => ({ el, hidden: hidden(el) }))
      .sort((a, b) => a.hidden - b.hidden);
    for (const { el } of waiting.slice(0, PER_FRAME)) {
      el.style.fontFamily = previewFamily(library, el.dataset.font!);
      delete el.dataset.font;
    }
    if (waiting.length > PER_FRAME) loadWaiting(root, library, busy);
  });
}
