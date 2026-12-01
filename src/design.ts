// "Preview in your design": how the text selected in a design application is shown in the grid.
import type { DesignSelection, Face } from "./api";

/** The style of a family closest to the one used in the document: what gets applied. */
export function closestFace(faces: Face[], reference: Face): Face {
  const distance = (f: Face) =>
    Math.abs(f.weight - reference.weight) +
    (f.italic === reference.italic ? 0 : 1000) +
    Math.abs(f.width - reference.width) * 50 -
    (f.psName === reference.psName ? 1 : 0);
  return faces.reduce((best, f) => (distance(f) < distance(best) ? f : best));
}

/** The selected text on one line, as the cards show it. */
export const oneLine = (text: string) => text.replace(/\s*\n\s*/g, " ").trim();

/** WCAG relative luminance of a `#rrggbb` colour. */
function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [low, high] = [luminance(a), luminance(b)].sort((x, y) => x - y);
  return (high + 0.05) / (low + 0.05);
}

/** Lines of text a card shows before cutting. */
export const MAX_LINES = 4;
/** Line height of a preview when the selection has an automatic one. */
const LINE_HEIGHT = 1.3;

/** The lines of the selected text, without the blank ones around it. */
export function designLines(text: string): string[] {
  const lines = text.split("\n").map((line) => line.trimEnd());
  while (lines.length && !lines[0]) lines.shift();
  while (lines.length && !lines[lines.length - 1]) lines.pop();
  return lines;
}

const clamp = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));
const round = (value: number) => Number(value.toFixed(4));
const em = (value: number) => `${round(value)}em`;

/** The text style of the selection. Lengths become `em`, so that they follow the preview size. */
function textStyle(selection: DesignSelection): string[] {
  const { size, tracking, align, features, stroke, shadow } = selection;
  const css: string[] = [];
  if (tracking) css.push(`letter-spacing:${em(tracking / 1000)}`);
  if (align) css.push(`text-align:${align}`);
  if (selection.case === "upper") css.push("text-transform:uppercase");
  else if (selection.case) css.push(`font-variant-caps:${selection.case === "smallCaps" ? "small-caps" : "all-small-caps"}`);
  if (features.length) css.push(`font-feature-settings:${features.map((f) => `"${f.slice(0, 4)}"${f.slice(4)}`).join(",")}`);
  if (size && stroke) {
    // The fill is painted over the stroke, which hides its inner half.
    css.push(`-webkit-text-stroke:${em(clamp((2 * stroke.width) / size, 0, 0.2))} ${stroke.color}`, "paint-order:stroke fill");
  }
  if (size && shadow) {
    const length = (v: number) => em(clamp(v / size, -1, 1));
    css.push(`text-shadow:${length(shadow.x)} ${length(shadow.y)} ${length(shadow.blur)} ${shadow.color}`);
  }
  return css;
}

/**
 * The style sheet giving the previews of the list the look of the selection. It is the same for
 * every font, so that all cards keep one height. A colour that would not read on the card
 * (`card`, `#rrggbb`) gets a backing of the opposite lightness. The backend checked the values.
 */
export function designCSS(selection: DesignSelection, card: string): string {
  const css = textStyle(selection);
  const { color, size } = selection;
  if (color) {
    css.push(`color:${color}`);
    if (/^#[0-9a-f]{6}$/i.test(card) && contrast(color, card) < 3) {
      css.push(`background:${luminance(color) < 0.18 ? "#f2f2f4" : "#1c1c1f"}`, "border-radius:6px", "padding-inline:8px");
    }
  }
  const lines = clamp(designLines(selection.text).length, 1, MAX_LINES);
  const leading = size && selection.leading ? clamp(selection.leading / size, 0.5, 4) : LINE_HEIGHT;
  const [x, y] = [selection.scaleX ?? 1, selection.scaleY ?? 1];
  // A tight line height would cut the ascenders of the first line and the descenders of the last.
  const room = Math.max(0, LINE_HEIGHT - leading);
  let sheet = `#family-list .preview, #family-list .t-preview { ${css.join(";")} }
#family-list .font-card .preview { line-height:${round(leading)}; padding-block:${em((room / 2) * y)}; height:calc(var(--preview-size, 28px) * ${round((leading * lines + room) * y)}) }`;
  if (x !== 1 || y !== 1) {
    sheet += `
#family-list .font-card .design-run { transform:scale(${round(x)}, ${round(y)}); width:${round(100 / x)}% }`;
  }
  return sheet;
}
