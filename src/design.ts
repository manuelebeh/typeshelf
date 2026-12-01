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

/** How the selection is framed in the cards: on its whole artboard, around the text, or alone. */
export type FrameMode = "artboard" | "area" | "text";

/** The framings the selection allows, best first. None when the plugin did not place the text. */
export function frameModes(selection: DesignSelection): FrameMode[] {
  if (!selection.frame || !selection.artboard || !selection.size) return [];
  return selection.backdrop ? ["artboard", "area", "text"] : ["area", "text"];
}

export function frameMode(selection: DesignSelection, wanted: string): FrameMode {
  const modes = frameModes(selection);
  return modes.find((mode) => mode === wanted) ?? modes[0] ?? "text";
}

/** The part of the artboard a card shows. */
export function frameView(selection: DesignSelection, mode: "artboard" | "area") {
  const frame = selection.frame!;
  const artboard = selection.artboard!;
  const whole = { x: 0, y: 0, width: artboard.width, height: artboard.height };
  if (mode === "artboard") return whole;
  const angle = (frame.rotation * Math.PI) / 180;
  const [cos, sin] = [Math.abs(Math.cos(angle)), Math.abs(Math.sin(angle))];
  // The rotated box, with a quarter more on each side: other fonts run longer.
  const width = (frame.width * cos + frame.height * sin) * 1.5;
  const height = (frame.width * sin + frame.height * cos) * 1.5;
  const left = Math.max(0, frame.x + (frame.width - width) / 2);
  const top = Math.max(0, frame.y + (frame.height - height) / 2);
  const right = Math.min(artboard.width, frame.x + (frame.width + width) / 2);
  const bottom = Math.min(artboard.height, frame.y + (frame.height + height) / 2);
  // A text outside its artboard is shown on its own surroundings.
  if (right <= left || bottom <= top) return { x: frame.x, y: frame.y, width: frame.width, height: frame.height };
  return { x: left, y: top, width: right - left, height: bottom - top };
}

const leadingOf = (selection: DesignSelection) =>
  selection.size && selection.leading ? clamp(selection.leading / selection.size, 0.5, 4) : null;

/** Cards with the text alone: as tall as its lines. */
function textRules(selection: DesignSelection): string {
  const lines = clamp(designLines(selection.text).length, 1, MAX_LINES);
  const leading = leadingOf(selection) ?? LINE_HEIGHT;
  const [x, y] = [selection.scaleX ?? 1, selection.scaleY ?? 1];
  // A tight line height would cut the ascenders of the first line and the descenders of the last.
  const room = Math.max(0, LINE_HEIGHT - leading);
  const card = `#family-list .font-card .preview { line-height:${round(leading)}; padding-block:${em((room / 2) * y)}; height:calc(var(--preview-size, 28px) * ${round((leading * lines + room) * y)}) }`;
  if (x === 1 && y === 1) return card;
  return `${card}
#family-list .font-card .design-run { transform:scale(${round(x)}, ${round(y)}); width:${round(100 / x)}% }`;
}

/**
 * Cards showing the text where it stands. Lengths are `cqw`, hundredths of the width of the
 * stage, so that the picture follows the width of the cards.
 */
function frameRules(selection: DesignSelection, mode: "artboard" | "area", backdrop: string | null): string {
  const view = frameView(selection, mode);
  const frame = selection.frame!;
  const artboard = selection.artboard!;
  const cqw = (length: number) => `${round((length / view.width) * 100)}cqw`;
  const ratio = round(view.width / view.height);
  const [x, y] = [selection.scaleX ?? 1, selection.scaleY ?? 1];
  const align = selection.align === "center" || selection.align === "right" ? selection.align : "left";
  // A line of point text grows from the side it is aligned on, whatever the width of the font.
  const anchor = { left: 0, center: 0.5, right: 1 }[align];
  const left = frame.x - view.x + (frame.wrap ? 0 : frame.width * anchor);
  const box = [
    `left:${cqw(left)}`,
    // Centred on the box: applications and the web view do not place the first line alike.
    `top:${cqw(frame.y - view.y + frame.height / 2)}`,
    `font-size:${cqw(selection.size!)}`,
    `line-height:${round(leadingOf(selection) ?? 1.2)}`,
    `transform:translate(${frame.wrap ? 0 : -100 * anchor}%, -50%) rotate(${round(frame.rotation)}deg)`,
  ];
  if (frame.wrap) box.push(`width:${cqw(frame.width)}`);
  const run = [`white-space:${frame.wrap ? "pre-wrap" : "pre"}`];
  if (x !== 1 || y !== 1) {
    run.push(`transform:scale(${round(x)}, ${round(y)})`, `transform-origin:${align} center`);
    if (frame.wrap) run.push(`width:${round(100 / x)}%`, "transform-origin:left center");
  }
  let sheet = `#family-list .font-card .preview { display:flex; align-items:center; justify-content:center; height:calc(var(--preview-size, 28px) * 4) }
#family-list .design-stage { width:min(100%, calc(var(--preview-size, 28px) * ${round(4 * ratio)})); aspect-ratio:${ratio} }
#family-list .design-box { ${box.join(";")} }
#family-list .design-box .design-run { ${run.join(";")} }`;
  if (backdrop) {
    sheet += `
#family-list .design-art { background-image:url("${backdrop}"); background-size:${cqw(artboard.width)} ${cqw(artboard.height)}; background-position:${cqw(-view.x)} ${cqw(-view.y)} }
#family-list .font-card .preview { background:none; padding-inline:0 }`;
  }
  return sheet;
}

/**
 * The style sheet giving the previews of the list the look of the selection. It is the same for
 * every font, so that all cards keep one height. A colour that would not read on the card
 * (`card`, `#rrggbb`) gets a backing of the opposite lightness; in the cards, the picture of
 * the artboard (`backdrop`, a URL) takes its place. The backend checked the values.
 */
export function designCSS(selection: DesignSelection, card: string, mode: FrameMode, backdrop: string | null): string {
  const css = textStyle(selection);
  const { color } = selection;
  if (color) {
    css.push(`color:${color}`);
    if (/^#[0-9a-f]{6}$/i.test(card) && contrast(color, card) < 3) {
      css.push(`background:${luminance(color) < 0.18 ? "#f2f2f4" : "#1c1c1f"}`, "border-radius:6px", "padding-inline:8px");
    }
  }
  const layout = mode === "text" ? textRules(selection) : frameRules(selection, mode, backdrop);
  return `#family-list .preview, #family-list .t-preview { ${css.join(";")} }
${layout}`;
}
