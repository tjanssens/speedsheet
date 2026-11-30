import { describe, expect, it } from "vitest";
import { formatQuickColors, parseQuickColors, QUICK_DEFAULT, quickDigit, quickKey, shade, STANDARD, themeRows } from "./palette";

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
  it("reads stored colors and falls back to the defaults", () => {
    expect(QUICK_DEFAULT).toHaveLength(9);
    expect(parseQuickColors(null)).toEqual(QUICK_DEFAULT);
    expect(parseQuickColors("garbage")).toEqual(QUICK_DEFAULT);
    const mine = [...QUICK_DEFAULT];
    mine[0] = 0x123456;
    mine[8] = 0xabcdef;
    expect(parseQuickColors(formatQuickColors(mine))).toEqual(mine);
    // A broken entry only resets that one.
    expect(parseQuickColors("#123456,nope")).toEqual([0x123456, ...QUICK_DEFAULT.slice(1)]);
  });

  it("reads the digit keys by physical key", () => {
    expect(quickDigit("Digit1")).toBe(1);
    expect(quickDigit("Digit9")).toBe(9);
    expect(quickDigit("Digit0")).toBe(0);
    expect(quickDigit("Numpad3")).toBe(3);
    expect(quickDigit("KeyA")).toBeNull();
    expect(quickDigit("F1")).toBeNull();
    expect([0, 8].map((s) => quickKey(s))).toEqual(["Ctrl+1", "Ctrl+9"]);
  });
});
