// Form-control check boxes over the cells (the "Ja / Nee" boxes of a questionnaire): where they
// are on the canvas, drawing them, and which one a click hits.
import type { Checkbox } from "./api";
import { luminance, rgbOf } from "./color";
import type { Grid } from "./grid";

const BOX = 12;

/** The control's rectangle on the canvas. Offsets stay inside their cell, whose width may differ
 * a little from Excel's. */
export function checkboxRect(g: Grid, b: Checkbox, top: number) {
  const x0 = g.xOf(b.c0) + Math.min(b.dx0, g.colWidth(b.c0));
  const y0 = g.yOf(b.r0, top) + Math.min(b.dy0, g.rowHeight(b.r0));
  const x1 = g.xOf(b.c1) + Math.min(b.dx1, g.colWidth(b.c1));
  const y1 = g.yOf(b.r1, top) + Math.min(b.dy1, g.rowHeight(b.r1));
  return { x: x0, y: y0, w: Math.max(BOX, x1 - x0), h: Math.max(BOX, y1 - y0) };
}

/** The check box under a canvas point, if any. Like Excel, its label counts too. */
export function checkboxAt(g: Grid, x: number, y: number): Checkbox | undefined {
  const top = g.topPx();
  for (let i = g.checkboxes.length - 1; i >= 0; i--) {
    const b = g.checkboxes[i];
    if (g.rowHeight(b.r0) === 0 || g.colWidth(b.c0) === 0) continue;
    // Not hidden under the frozen rows or columns when scrolled.
    if ((b.r0 >= g.frozenRows && y < g.yOf(g.frozenRows, top)) || (b.c0 >= g.frozenCols && x < g.xOf(g.frozenCols))) continue;
    const r = checkboxRect(g, b, top);
    if (x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h) return b;
  }
  return undefined;
}

/** Draw the check boxes that reach into a block of cells (the caller clipped to it). */
export function drawCheckboxes(g: Grid, ctx: CanvasRenderingContext2D, r0: number, r1: number, c0: number, c1: number, top: number) {
  if (g.checkboxes.length === 0) return;
  const C = g.colors;
  ctx.save();
  ctx.font = '11px Tahoma, system-ui, -apple-system, "Segoe UI", Roboto, Ubuntu, sans-serif';
  ctx.textBaseline = "middle";
  ctx.textAlign = "left";
  for (const b of g.checkboxes) {
    if (b.r1 < r0 || b.r0 > r1 || b.c1 < c0 || b.c0 > c1) continue;
    if (g.rowHeight(b.r0) === 0 || g.colWidth(b.c0) === 0) continue;
    const r = checkboxRect(g, b, top);
    // The label is readable on the cell's fill, like cell text.
    const cell = g.cellAt(b.r0, b.c0);
    const fill = cell ? g.styles[cell.style]?.fill : undefined;
    const ink = fill === undefined ? C.text : luminance(rgbOf(fill)) > 0.35 ? "#000000" : "#ffffff";
    const bx = Math.round(r.x + 1) + 0.5;
    const by = Math.round(r.y + (r.h - BOX) / 2) + 0.5;
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(bx, by, BOX, BOX);
    ctx.strokeStyle = fill !== undefined ? "#404040" : C.dark ? "#a0a0a0" : "#404040";
    ctx.lineWidth = 1;
    ctx.strokeRect(bx, by, BOX, BOX);
    if (b.state === 1) {
      ctx.strokeStyle = "#1a1a1a";
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(bx + 2.5, by + 6);
      ctx.lineTo(bx + 5, by + 8.5);
      ctx.lineTo(bx + 9.5, by + 3);
      ctx.stroke();
    } else if (b.state === 2) {
      ctx.fillStyle = "#808080";
      ctx.fillRect(bx + 3, by + 3, BOX - 6, BOX - 6);
    }
    if (b.label) {
      ctx.fillStyle = ink;
      ctx.fillText(b.label.split("\n")[0], bx + BOX + 4, by + BOX / 2);
    }
  }
  ctx.restore();
}
