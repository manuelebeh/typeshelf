// The outline of a glyph as a picture: its curve, its points and the guides of the style.

import type { FaceMetrics } from "./api";

export interface GlyphOutline {
  glyphId: number;
  name: string | null;
  /** SVG path data in font units, y going up. */
  path: string;
  points: { x: number; y: number; on: boolean }[];
  handles: [number, number, number, number][];
  advance: number;
  bounds: [number, number, number, number] | null;
  metrics: FaceMetrics;
}

/** The part of the plane to show, in font units with y going up: the glyph and the vertical measures, with some room. */
function frame(o: GlyphOutline) {
  const m = o.metrics;
  const [x0, y0, x1, y1] = o.bounds ?? [0, 0, 0, 0];
  const pad = m.unitsPerEm * 0.08;
  const left = Math.min(0, x0) - pad;
  const right = Math.max(o.advance, x1) + pad;
  const bottom = Math.min(m.descender, y0) - pad;
  const top = Math.max(m.ascender, y1) + pad;
  return { left, right, bottom, top };
}

/** The picture of an outline, with the guides, and the points and their handles when asked. */
export function outlineSvg(o: GlyphOutline, withPoints: boolean): string {
  const { left, right, bottom, top } = frame(o);
  const m = o.metrics;
  const radius = m.unitsPerEm * 0.013;
  const guide = (y: number, name: string) => `<line class="o-guide" x1="${left}" x2="${right}" y1="${y}" y2="${y}"><title>${name}</title></line>`;
  const guides = [guide(0, "baseline"), guide(m.xHeight, "x-height"), guide(m.capHeight, "cap height"), guide(m.ascender, "ascender"), guide(m.descender, "descender")];
  const sides = [0, o.advance].map((x) => `<line class="o-guide o-side" x1="${x}" x2="${x}" y1="${bottom}" y2="${top}"/>`);
  const handles = withPoints ? o.handles.map(([x1, y1, x2, y2]) => `<line class="o-handle" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}"/>`) : [];
  const points = withPoints
    ? o.points.map((p) => (p.on ? `<rect class="o-on" x="${p.x - radius}" y="${p.y - radius}" width="${radius * 2}" height="${radius * 2}"/>` : `<circle class="o-off" cx="${p.x}" cy="${p.y}" r="${radius}"/>`))
    : [];
  // The group flips the plane: font units go up, the page goes down.
  return `<svg class="outline-svg" viewBox="${left} ${-top} ${right - left} ${top - bottom}" aria-hidden="true">
    <g transform="scale(1 -1)">${sides.join("")}${guides.join("")}<path class="o-fill" d="${o.path}"/>${handles.join("")}${points.join("")}</g></svg>`;
}

/** A standalone SVG file of the glyph, ready to paste in a design tool: tight on the vertical measures. */
export function outlineFile(o: GlyphOutline): string {
  const { ascender, descender } = o.metrics;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 ${-ascender} ${o.advance} ${ascender - descender}"><path transform="scale(1 -1)" d="${o.path}"/></svg>`;
}
