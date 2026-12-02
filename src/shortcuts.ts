import { N_ } from "./i18n";

/** A key combination written "Mod+Shift+R": Mod is ⌘ on macOS and Ctrl elsewhere. */
export type Keys = string | { mac: string; other: string };

export interface Shortcut {
  id: string;
  keys: Keys;
  /** English text, translated with `t()` when shown. */
  label: string;
  group: string;
  /** Also works while typing in a field (the others are left to the field). */
  typing?: boolean;
}

export const SHORTCUTS: Shortcut[] = [
  { id: "toggle", keys: "Mod+E", label: N_("Activate or deactivate"), group: N_("Fonts") },
  { id: "star", keys: "Mod+D", label: N_("Add to or remove from favorites"), group: N_("Fonts") },
  { id: "reveal", keys: "Mod+Shift+R", label: N_("Show in Finder / file explorer"), group: N_("Fonts") },
  { id: "remove", keys: "Mod+Backspace", label: N_("Remove from library…"), group: N_("Fonts") },
  { id: "compare", keys: "Mod+Shift+C", label: N_("Compare"), group: N_("Fonts") },
  { id: "inspector", keys: "Mod+I", label: N_("Show or hide the details"), group: N_("View") },
  { id: "grid", keys: "Mod+1", label: N_("Grid"), group: N_("View") },
  { id: "rows", keys: "Mod+2", label: N_("List"), group: N_("View") },
  { id: "bigger", keys: "Mod+Plus", label: N_("Larger previews"), group: N_("View") },
  { id: "smaller", keys: "Mod+Minus", label: N_("Smaller previews"), group: N_("View") },
  { id: "search", keys: "Mod+F", label: N_("Search"), group: N_("Navigation"), typing: true },
  { id: "back", keys: { mac: "Mod+[", other: "Alt+ArrowLeft" }, label: N_("Back"), group: N_("Navigation") },
  { id: "forward", keys: { mac: "Mod+]", other: "Alt+ArrowRight" }, label: N_("Forward"), group: N_("Navigation") },
  { id: "import", keys: "Mod+O", label: N_("Import fonts"), group: N_("Library") },
  { id: "collection", keys: "Mod+N", label: N_("New collection"), group: N_("Library") },
  { id: "settings", keys: "Mod+,", label: N_("Settings"), group: N_("Application"), typing: true },
  { id: "shortcuts", keys: "Mod+/", label: N_("Keyboard shortcuts"), group: N_("Application"), typing: true },
];

const keysOf = (keys: Keys, mac: boolean) => (typeof keys === "string" ? keys : mac ? keys.mac : keys.other);

/** The key of an event as the registry spells it. */
function keyName(e: KeyboardEvent): string {
  const k = e.key;
  if (k === "+" || k === "=") return "Plus";
  if (k === "-" || k === "_") return "Minus";
  return k.length === 1 ? k.toUpperCase() : k;
}

/** Whether the event is exactly this combination (no modifier more, none less). */
export function matches(e: KeyboardEvent, keys: Keys, mac: boolean): boolean {
  const parts = keysOf(keys, mac).split("+");
  // "Mod+Plus" is split like any other; a key that is itself "+" is spelled Plus.
  const key = parts[parts.length - 1];
  const mods = new Set(parts.slice(0, -1));
  const mod = mac ? e.metaKey : e.ctrlKey;
  const wants = (name: string) => mods.has(name);
  if (mod !== wants("Mod")) return false;
  if (!mac && e.metaKey) return false;
  if (mac && e.ctrlKey) return false;
  if (e.shiftKey !== wants("Shift") && !(key === "Plus" && e.shiftKey)) return false;
  if (e.altKey !== wants("Alt")) return false;
  return keyName(e) === key.toUpperCase() || keyName(e) === key;
}

/** The combination for the person: ⌘⇧R on macOS, Ctrl+Shift+R elsewhere. */
export function display(keys: Keys, mac: boolean): string {
  const parts = keysOf(keys, mac).split("+");
  const names: Record<string, string> = mac
    ? { Mod: "⌘", Shift: "⇧", Alt: "⌥", Backspace: "⌫", Plus: "+", Minus: "−", ArrowLeft: "←", ArrowRight: "→" }
    : { Mod: "Ctrl", Backspace: "Backspace", Plus: "+", Minus: "−", ArrowLeft: "←", ArrowRight: "→" };
  const shown = parts.map((p) => names[p] ?? p);
  return mac ? shown.join("") : shown.join("+");
}

export function find(e: KeyboardEvent, mac: boolean): Shortcut | undefined {
  return SHORTCUTS.find((s) => matches(e, s.keys, mac));
}

/** The accelerator of a key press for the global shortcut ("CommandOrControl+Alt+T"), or null while only modifiers are held. */
export function accelerator(e: KeyboardEvent): string | null {
  if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return null;
  const mods = [e.ctrlKey || e.metaKey ? "CommandOrControl" : "", e.altKey ? "Alt" : "", e.shiftKey ? "Shift" : ""].filter(Boolean);
  // A global shortcut without Ctrl/Cmd or Alt would take a plain key away from every application.
  if (!(e.ctrlKey || e.metaKey || e.altKey)) return null;
  const code = e.code.startsWith("Key") ? e.code.slice(3) : e.code.startsWith("Digit") ? e.code.slice(5) : e.code;
  return [...mods, code].join("+");
}

/** "CommandOrControl+Alt+T" for the person. */
export function displayAccelerator(value: string, mac: boolean): string {
  const names: Record<string, string> = mac
    ? { CommandOrControl: "⌘", Alt: "⌥", Shift: "⇧" }
    : { CommandOrControl: "Ctrl", Alt: "Alt", Shift: "Shift" };
  const shown = value.split("+").map((p) => names[p] ?? p);
  return mac ? shown.join("") : shown.join("+");
}
