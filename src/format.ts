// Cell formatting: fill color and text color for the selection, from the toolbar, the context
// menu and the shortcuts (Ctrl+1 … Ctrl+9 quick colors, Ctrl+0 no colors).
import { call, type EditResult } from "./api";
import { app, curSheet, grid } from "./app";
import { afterEdit } from "./book";
import { hex } from "./color";
import { commitEdit } from "./editing";
import { formatQuickColors, parseQuickColors, QUICK_DEFAULT, quickKey, STANDARD, themeRows } from "./palette";
import { openColorPicker, openQuickColors } from "./popover";
import { $, isMac, spawn } from "./ui";

export type ColorTarget = "fill" | "color";

const QUICK_KEY = "quickColors";
const modName = isMac ? "⌘" : "Ctrl";

/** The quick colors live in this browser profile, like the theme choice. */
const quickPrefs = {
  load(): number[] {
    try {
      return parseQuickColors(localStorage.getItem(QUICK_KEY));
    } catch {
      return [...QUICK_DEFAULT];
    }
  },
  save(colors: number[]) {
    try {
      localStorage.setItem(QUICK_KEY, formatQuickColors(colors));
    } catch {
      /* the colors only last this session */
    }
  },
};

type Change = { fill: number | null } | { color: number | null } | "noColors";

/** Apply a fill or text color (null: none) to the selected cells. */
export async function setColor(target: ColorTarget, color: number | null) {
  await applyChange(target === "fill" ? { fill: color } : { color });
}

/** Ctrl+0: no fill and the automatic text color. */
export const clearColors = () => spawn(applyChange("noColors"), "Can't change the color");

async function applyChange(change: Change) {
  await commitEdit(0, 0);
  const s = curSheet();
  const sel = grid.selection;
  // Whole columns, rows or the whole sheet (selected from the headers) are cut to the used range.
  const r = {
    r0: sel.r0,
    c0: sel.c0,
    r1: sel.r1 >= grid.rowCount - 1 ? Math.max(sel.r0, s.rows - 1) : sel.r1,
    c1: sel.c1 >= grid.colCount - 1 ? Math.max(sel.c0, s.cols - 1) : sel.c1,
  };
  const res = await call<EditResult>("set_format", { sheet: app.sheet, ...r, change });
  afterEdit(res, false);
}

const buttonOf = (target: ColorTarget) => $(`[data-cmd="${target === "fill" ? "fillColor" : "textColor"}"]`);

function showSwatch(target: ColorTarget) {
  const bar = buttonOf(target).querySelector<HTMLElement>(".color-bar");
  if (bar) bar.style.background = hex(app.lastColor[target]);
}

/** The palette for fill or text color, under its toolbar button or at (x, y). */
export function pickColor(target: ColorTarget, at?: { x: number; y: number }) {
  const btn = buttonOf(target).getBoundingClientRect();
  const x = at?.x ?? btn.left;
  const y = at?.y ?? btn.bottom + 4;
  openColorPicker({
    x,
    y,
    noneLabel: target === "fill" ? "No fill" : "Automatic",
    theme: themeRows(),
    standard: STANDARD,
    current: app.lastColor[target],
    onPick: (c) => {
      if (c !== null) {
        app.lastColor[target] = c;
        showSwatch(target);
      }
      spawn(setColor(target, c), "Can't change the color");
    },
    footer: target === "fill" ? { label: `Quick colors (${modName}+1 … ${modName}+9)…`, action: () => editQuickColors({ x, y }) } : undefined,
  });
}

/** Fill the selection with quick color `slot` (0 … 8, for Ctrl+1 … Ctrl+9). */
export function applyQuickColor(slot: number) {
  const c = app.quickColors[slot];
  if (c === undefined) return;
  app.lastColor.fill = c;
  showSwatch("fill");
  spawn(setColor("fill", c), "Can't change the color");
}

export function editQuickColors(at: { x: number; y: number }) {
  openQuickColors({
    ...at,
    colors: app.quickColors,
    keyOf: (slot) => quickKey(slot, modName),
    clearKey: `${modName}+0`,
    onChange: (slot, color) => {
      app.quickColors[slot] = color;
      quickPrefs.save(app.quickColors);
    },
    onReset: () => {
      app.quickColors = [...QUICK_DEFAULT];
      quickPrefs.save(app.quickColors);
    },
  });
}

export const cmdFillColor = () => pickColor("fill");
export const cmdTextColor = () => pickColor("color");

export function setupFormat() {
  app.quickColors = quickPrefs.load();
  showSwatch("fill");
  showSwatch("color");
}
