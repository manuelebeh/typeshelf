// Comparing styles: the same text set in each of them, on one baseline, with the guides of their measures.
import type { FaceMetrics } from "./api";
import { t } from "./i18n";
import { TAG_COLORS } from "./tags";

/** The most styles compared at once. */
export const COMPARE_MAX = 6;

export type CompareMode = "side" | "overlay";

/** One colour per style, taken from the palette of the tags. */
export const COMPARE_COLORS = ["blue", "red", "green", "orange", "purple", "teal"].map((key) => TAG_COLORS[key]);

export interface Compared {
  /** The `font-family` value of the style. */
  css: string;
  /** Not known until the file has been read. */
  metrics: FaceMetrics | null;
  color: string;
}

const esc = (value: string) => value.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/** Where the guides of a style fall at a size: pixels from the baseline, positive going down. */
export function guides(m: FaceMetrics, size: number) {
  const px = (units: number) => (-units / m.unitsPerEm) * size;
  return { ascender: px(m.ascender), capHeight: px(m.capHeight), xHeight: px(m.xHeight), baseline: 0, descender: px(m.descender) };
}

/** Room above and below the baseline for the tallest style, with typical proportions where the measures are unknown. */
function reach(items: Compared[], size: number) {
  let up = 0;
  let down = 0;
  for (const { metrics } of items) {
    const g = metrics ? guides(metrics, size) : null;
    up = Math.max(up, g ? -Math.min(g.ascender, g.capHeight) : size * 0.8);
    down = Math.max(down, g ? g.descender : size * 0.22);
  }
  return { up, down };
}

const PAD = 10;

/** One picture: every style of `group` on the same baseline. */
function picture(group: Compared[], all: Compared[], text: string, size: number, overlay: boolean, labels: boolean): string {
  const { up, down } = reach(all, size);
  const base = PAD + up;
  const height = Math.ceil(base + down + PAD);
  const line = (y: number, color: string, opacity: number, dash = "") =>
    `<line x1="0" x2="100%" y1="${y.toFixed(1)}" y2="${y.toFixed(1)}" stroke="${color}" stroke-opacity="${opacity}"${dash ? ` stroke-dasharray="${dash}"` : ""}/>`;
  let marks = line(base, "currentColor", overlay ? 0.45 : 0.5);
  const names: [keyof ReturnType<typeof guides>, string][] = [
    ["ascender", t("Ascender")],
    ["capHeight", t("Capitals")],
    ["xHeight", t("x-height")],
    ["descender", t("Descender")],
  ];
  group.forEach((item, i) => {
    if (!item.metrics) return;
    const g = guides(item.metrics, size);
    // Two names closer than a line of text would overlap: the nearer one to the baseline stays.
    const labelled: number[] = [0];
    for (const [key, name] of [...names].sort((a, b) => Math.abs(g[a[0]]) - Math.abs(g[b[0]]))) {
      // Over each other, the styles keep the heights people compare: they would be a thicket with all five.
      if (overlay && (key === "ascender" || key === "descender")) continue;
      const tall = key === "ascender" || key === "descender";
      marks += line(base + g[key], overlay ? item.color : "currentColor", overlay ? 0.7 : tall ? 0.3 : 0.4, tall ? "1.5 3" : "5 3");
      const at = g[key];
      if (labels && i === 0 && ![...labelled].some((y) => Math.abs(y - at) < 11)) {
        labelled.push(at);
        marks += `<text x="100%" y="${(base + g[key] - 2).toFixed(1)}" dx="-4" text-anchor="end" font-size="10" font-family="system-ui, sans-serif" fill="currentColor" fill-opacity="0.55">${esc(name)}</text>`;
      }
    }
  });
  const runs = group
    .map(
      (item) =>
        `<text x="${PAD}" y="${base.toFixed(1)}" font-family="${esc(item.css)}" font-size="${size}" fill="${overlay ? item.color : "currentColor"}"${overlay ? ' fill-opacity="0.65"' : ""}>${esc(text)}</text>`,
    )
    .join("");
  return `<svg class="compare-svg" width="100%" height="${height}" aria-hidden="true">${marks}${runs}</svg>`;
}

/** The pictures of a comparison: one for each style, or a single one with all of them on top of each other. */
export function compareSvgs(items: Compared[], text: string, size: number, mode: CompareMode): string[] {
  if (mode === "overlay") return [picture(items, items, text, size, true, true)];
  // The names of the guides are written once, on the first picture.
  return items.map((item, k) => picture([item], items, text, size, false, k === 0));
}

/** The measures of the styles, in font units and in hundredths of the em. */
export function metricsTable(rows: { name: string; color: string; metrics: FaceMetrics | null }[]): string {
  const share = (units: number, m: FaceMetrics) => `${units}<span class="muted"> · ${Math.round((units / m.unitsPerEm) * 1000) / 10}%</span>`;
  const head = [t("Style"), t("Units per em"), t("Ascender"), t("Descender"), t("Line gap"), t("Capitals"), t("x-height"), t("x-height ÷ capitals")];
  const body = rows
    .map(({ name, color, metrics: m }) => {
      const cells = m
        ? [
            String(m.unitsPerEm),
            share(m.ascender, m),
            share(m.descender, m),
            share(m.lineGap, m),
            share(m.capHeight, m),
            share(m.xHeight, m),
            m.capHeight ? (m.xHeight / m.capHeight).toFixed(2) : "–",
          ]
        : Array(7).fill("…");
      return `<tr><th scope="row"><span class="compare-dot" style="background:${color}"></span>${esc(name)}</th>${cells.map((c) => `<td>${c}</td>`).join("")}</tr>`;
    })
    .join("");
  return `<div class="compare-scroll"><table class="compare-table"><thead><tr>${head.map((h, i) => `<th scope="col"${i ? ' class="num"' : ""}>${esc(h)}</th>`).join("")}</tr></thead><tbody>${body}</tbody></table></div>`;
}
