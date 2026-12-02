// Icon fonts: what a symbol is called, how a search finds it and what can be copied from it.

import type { IconGlyph } from "./api";

/** Whether a family is made of symbols rather than text, judging by its class and its name. */
export const looksLikeIcons = (name: string, classification: string): boolean =>
  classification === "symbol" || /\b(icons?|awesome|glyphicons?|symbols?|dingbats?|webdings?|wingdings?|feather|ionicons?|remix|codicon|octicons?|boxicons?|bootstrap-icons|fontello)\b/i.test(name);

const hex = (cp: number) => cp.toString(16).toUpperCase().padStart(4, "0");

/** The code of a symbol as Unicode writes it. */
export const codeOf = (g: IconGlyph): string => (g.codepoint === null ? "" : `U+${hex(g.codepoint)}`);

/** What names a symbol best: the word of its ligature, then the name in the font, then its code. */
export const labelOf = (g: IconGlyph): string => g.ligatures[0] ?? g.name ?? (codeOf(g) || `#${g.glyphId}`);

/** Whether a search finds a symbol: in its names, its ligature words, its code or as the character itself. */
export function iconMatches(g: IconGlyph, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  const code = q.replace(/^(u\+|\\|0x)/, "");
  if (/^[0-9a-f]{4,6}$/.test(code) && g.codepoint !== null && hex(g.codepoint) === code.toUpperCase().padStart(4, "0")) return true;
  if (g.codepoint !== null && [...q].length === 1 && String.fromCodePoint(g.codepoint) === q) return true;
  const words = q.split(/[\s_-]+/).filter(Boolean);
  const hay = [g.name, ...g.ligatures].filter(Boolean).join(" ").toLowerCase().replace(/[_-]/g, " ");
  return words.every((w) => hay.includes(w));
}

/** The things that can be copied from a symbol, for a web page or for code. */
export function copyForms(g: IconGlyph): { key: string; label: string; text: string }[] {
  const forms: { key: string; label: string; text: string }[] = [];
  if (g.codepoint !== null) {
    forms.push({ key: "char", label: "Character", text: String.fromCodePoint(g.codepoint) });
    forms.push({ key: "css", label: "CSS code", text: `\\${hex(g.codepoint).toLowerCase()}` });
    forms.push({ key: "html", label: "HTML entity", text: `&#x${hex(g.codepoint)};` });
  }
  if (g.ligatures[0]) forms.push({ key: "ligature", label: "Ligature word", text: g.ligatures[0] });
  if (g.name) forms.push({ key: "name", label: "Name", text: g.name });
  return forms;
}
