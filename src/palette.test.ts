import { describe, expect, it } from "vitest";
import { formatQuickColors, parseQuickColors, quickKey, quickSlot, shade, STANDARD, themeRows } from "./palette";

describe("color palette", () => {
  it("lightens and darkens", () => {
    expect(shade(0x4472c4, 0)).toBe(0x4472c4);
    expect(shade(0x000000, 0.5)).toBe(0x808080);
    expect(shade(0xffffff, -0.5)).toBe(0x808080);
    expect(shade(0x4472c4, 1)).toBe(0xffffff);
    expect(shade(0x4472c4, -1)).toBe(0x000000);
  });

  it("is laid out like Excel's: 6 theme rows and a standard row of 10", () => {
    const rows = themeRows();
    expect(rows).toHaveLength(6);
    for (const r of rows) expect(r).toHaveLength(10);
    expect(STANDARD).toHaveLength(10);
    for (const c of [...rows.flat(), ...STANDARD]) expect(c).toBe(c & 0xffffff);
    // White gets darker variants, black lighter ones, other colors both.
    expect(rows[1][0]).toBe(shade(0xffffff, -0.05));
    expect(rows[1][1]).toBe(shade(0x000000, 0.5));
    expect(rows[1][4]).toBe(shade(0x4472c4, 0.8));
    expect(rows[5][4]).toBe(shade(0x4472c4, -0.5));
  });
});

describe("quick colors", () => {
  it("reads stored colors and falls back to the standard ones", () => {
    expect(parseQuickColors(null)).toEqual(STANDARD);
    expect(parseQuickColors("garbage")).toEqual(STANDARD);
    const mine = [...STANDARD];
    mine[0] = 0x123456;
    mine[9] = 0xabcdef;
    expect(parseQuickColors(formatQuickColors(mine))).toEqual(mine);
    // A broken entry only resets that one.
    expect(parseQuickColors("#123456,nope")).toEqual([0x123456, ...STANDARD.slice(1)]);
  });

  it("maps Ctrl+1 … Ctrl+0 to the ten colors, by physical key", () => {
    expect(quickSlot("Digit1")).toBe(0);
    expect(quickSlot("Digit9")).toBe(8);
    expect(quickSlot("Digit0")).toBe(9);
    expect(quickSlot("Numpad3")).toBe(2);
    expect(quickSlot("KeyA")).toBeNull();
    expect(quickSlot("F1")).toBeNull();
    expect([0, 8, 9].map((s) => quickKey(s))).toEqual(["Ctrl+1", "Ctrl+9", "Ctrl+0"]);
  });
});
