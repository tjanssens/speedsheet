import { describe, expect, it } from "vitest";
import { layoutRuns } from "./rich-text";

// Every character is 2 wide in run 0 (the "bold" run in these tests) and 1 wide in the others.
const measure = (t: string, run: number) => t.length * (run === 0 ? 2 : 1);
const text = (l: { pieces: { text: string }[] }) => l.pieces.map((p) => p.text).join("|");

describe("layoutRuns", () => {
  it("keeps runs on one line without a width, and breaks at newlines", () => {
    const lines = layoutRuns([{ text: "Doel: ", font: { bold: true } }, { text: "waarom?\nOm te" }], measure);
    expect(lines.map(text)).toEqual(["Doel: |waarom?", "Om te"]);
    expect(lines[0].pieces[1].x).toBe(12);
    expect(lines[0].width).toBe(19);
  });

  it("wraps words across runs and drops spaces at a wrap", () => {
    const lines = layoutRuns([{ text: "ab ", font: { bold: true } }, { text: "cd ef gh" }], measure, 9);
    expect(lines.map(text)).toEqual(["ab |cd", "ef gh"]);
    expect(lines[1].pieces[0].x).toBe(0);
    expect(lines[1].width).toBe(5);
  });

  it("breaks a word longer than the line", () => {
    const lines = layoutRuns([{ text: "abcdefghij" }], measure, 8);
    expect(lines.map(text)).toEqual(["abcd", "efgh", "ij"]);
  });

  it("makes progress when not even one character fits", () => {
    const lines = layoutRuns([{ text: "ab" }], measure, 0);
    expect(lines.map(text)).toEqual(["a", "b"]);
  });

  it("keeps empty lines of the text", () => {
    const lines = layoutRuns([{ text: "a\n\nb" }], measure, 10);
    expect(lines.map(text)).toEqual(["a", "", "b"]);
  });
});
