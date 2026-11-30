// The colors offered for cell fill and text, laid out like Excel's palette: ten theme colors
// with lighter and darker variants, then a row of standard colors.

/** Office theme colors, as in a new Excel workbook. */
const THEME = [0xffffff, 0x000000, 0xe7e6e6, 0x44546a, 0x4472c4, 0xed7d31, 0xa5a5a5, 0xffc000, 0x5b9bd5, 0x70ad47];

export const STANDARD = [0xc00000, 0xff0000, 0xffc000, 0xffff00, 0x92d050, 0x00b050, 0x00b0f0, 0x0070c0, 0x002060, 0x7030a0];

/** Move a color toward white (t > 0) or black (t < 0) by |t|. */
export function shade(c: number, t: number) {
  const ch = (v: number) => Math.round(t >= 0 ? v + (255 - v) * t : v * (1 + t));
  return (ch((c >> 16) & 255) << 16) | (ch((c >> 8) & 255) << 8) | ch(c & 255);
}

/** The theme part of the palette: one row of base colors, then five rows of variants. */
export function themeRows(): number[][] {
  const steps = (c: number) => {
    if (c === 0xffffff || c === 0xe7e6e6) return [-0.05, -0.15, -0.25, -0.35, -0.5];
    if (c === 0x000000) return [0.5, 0.35, 0.25, 0.15, 0.05];
    return [0.8, 0.6, 0.4, -0.25, -0.5];
  };
  const rows = [THEME];
  for (let i = 0; i < 5; i++) rows.push(THEME.map((c) => shade(c, steps(c)[i])));
  return rows;
}

/** Ctrl+1 … Ctrl+9: nine fill colors the user can set; standard colors at first (Ctrl+0 takes
 * the colors off). */
export const QUICK_DEFAULT = [0xc00000, 0xff0000, 0xffc000, 0xffff00, 0x92d050, 0x00b050, 0x00b0f0, 0x0070c0, 0x7030a0];

/** The stored quick colors ("#rrggbb,..."), with defaults for anything missing or broken. */
export function parseQuickColors(stored: string | null): number[] {
  const parts = (stored ?? "").split(",");
  return QUICK_DEFAULT.map((d, i) => {
    const m = /^#([0-9a-f]{6})$/i.exec(parts[i]?.trim() ?? "");
    return m ? parseInt(m[1], 16) : d;
  });
}

export function formatQuickColors(colors: number[]) {
  return colors.map((c) => "#" + c.toString(16).padStart(6, "0")).join(",");
}

/** Which digit key this is: 1 … 9 for the quick colors, 0 for "no colors". The digit row (also
 * with Shift, as on AZERTY) and the numeric keypad, by physical key, not by character. */
export function quickDigit(code: string): number | null {
  const m = /^(?:Digit|Numpad)([0-9])$/.exec(code);
  return m ? Number(m[1]) : null;
}

/** "Ctrl+1" … "Ctrl+9" for quick color 0 … 8. */
export const quickKey = (slot: number, mod = "Ctrl") => `${mod}+${slot + 1}`;
