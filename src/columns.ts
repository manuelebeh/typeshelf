// The columns of the table view that can be shown, hidden and put in another order.
// What each one displays lives in main.ts: it needs the helpers of the list.

export type ColumnId = "star" | "format" | "added" | "styles" | "class" | "weight" | "designer" | "foundry" | "version" | "glyphs" | "variable" | "tags" | "used";

/** The width of each column in the grid of the table, and whether its content is centred. */
export const COLUMNS: Record<ColumnId, { track: string; min: number; center?: boolean }> = {
  star: { track: "40px", min: 40, center: true },
  format: { track: "150px", min: 150 },
  added: { track: "110px", min: 110 },
  styles: { track: "70px", min: 70 },
  class: { track: "130px", min: 130 },
  weight: { track: "90px", min: 90 },
  designer: { track: "150px", min: 150 },
  foundry: { track: "150px", min: 150 },
  version: { track: "100px", min: 100 },
  glyphs: { track: "70px", min: 70 },
  variable: { track: "80px", min: 80 },
  tags: { track: "minmax(120px, 1fr)", min: 120 },
  used: { track: "minmax(150px, 1fr)", min: 150 },
};

export const ALL_COLUMNS = Object.keys(COLUMNS) as ColumnId[];

/** What the table showed before the columns could be chosen. */
export const DEFAULT_COLUMNS: ColumnId[] = ["star", "format", "added"];

/** The saved columns: what is unknown or repeated is dropped; nothing saved gives the default. */
export function parseColumns(raw: string): ColumnId[] {
  try {
    const list: unknown = JSON.parse(raw);
    if (!Array.isArray(list)) return DEFAULT_COLUMNS;
    const seen = new Set<string>();
    return list.filter((id): id is ColumnId => typeof id === "string" && id in COLUMNS && !seen.has(id) && !!seen.add(id));
  } catch {
    return DEFAULT_COLUMNS;
  }
}

/** The columns of the grid: chevron, dot, preview and name, then the chosen ones, then the switch. */
export function gridTemplate(columns: ColumnId[]): string {
  return ["30px", "14px", "minmax(180px, 1.5fr)", "minmax(170px, 1fr)", ...columns.map((id) => COLUMNS[id].track), "48px"].join(" ");
}

/** Under this width the table scrolls sideways instead of squeezing its columns. */
export function tableMinWidth(columns: ColumnId[]): number {
  // The fixed columns, the gaps between all of them and the padding on both sides.
  const fixed = 30 + 14 + 180 + 170 + 48;
  const count = 5 + columns.length;
  return fixed + columns.reduce((sum, id) => sum + COLUMNS[id].min, 0) + (count - 1) * 10 + 34;
}

/** `id` moved to the place of `before` (or to the end), the other columns keeping their order. */
export function moveColumn(columns: ColumnId[], id: ColumnId, before: ColumnId | null): ColumnId[] {
  const rest = columns.filter((c) => c !== id);
  const at = before ? rest.indexOf(before) : -1;
  rest.splice(at < 0 ? rest.length : at, 0, id);
  return rest;
}
