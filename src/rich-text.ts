// Rich text in a cell: runs of text in their own fonts (a bold word inside a sentence). Laying
// out the runs into lines is pure logic, measured by a function, so it is tested without a canvas.
import type { TextRun } from "./api";

/** A piece of one line: text in one font, at x from the start of the line. */
export interface Piece {
  text: string;
  run: number;
  x: number;
  w: number;
}

export interface Line {
  pieces: Piece[];
  width: number;
}

/** Width of `text` in the font of run `run`. */
export type Measure = (text: string, run: number) => number;

/**
 * Lay out runs into lines. Without `width` only line breaks ("\n") start a new line; with it,
 * words wrap like in a wrapped cell, and a word longer than a line is broken.
 */
export function layoutRuns(runs: TextRun[], measure: Measure, width?: number): Line[] {
  const lines: Line[] = [];
  let line: Line = { pieces: [], width: 0 };
  // The line was started by wrapping: spaces at its start are dropped, like in Excel.
  let soft = false;
  const push = (text: string, run: number) => {
    const last = line.pieces[line.pieces.length - 1];
    if (last && last.run === run) {
      last.text += text;
      last.w = measure(last.text, run);
    } else line.pieces.push({ text, run, x: line.width, w: measure(text, run) });
    const end = line.pieces[line.pieces.length - 1];
    line.width = end.x + end.w;
  };
  const newLine = (wrapped: boolean) => {
    // Trailing spaces do not count for alignment.
    const last = line.pieces[line.pieces.length - 1];
    if (wrapped && last && /\s$/.test(last.text)) {
      last.text = last.text.trimEnd();
      last.w = measure(last.text, last.run);
      line.width = last.x + last.w;
    }
    lines.push(line);
    line = { pieces: [], width: 0 };
    soft = wrapped;
  };
  runs.forEach((r, i) => {
    r.text.split("\n").forEach((para, p) => {
      if (p > 0) newLine(false);
      if (width === undefined) {
        if (para) push(para, i);
        return;
      }
      for (const tok of para.split(/(\s+)/)) {
        if (!tok) continue;
        if (/^\s+$/.test(tok)) {
          if (!(soft && line.pieces.length === 0)) push(tok, i);
          continue;
        }
        let rest = tok;
        while (rest) {
          if (line.width + measure(rest, i) <= width) {
            push(rest, i);
            break;
          }
          if (line.pieces.length > 0) {
            newLine(true);
            continue;
          }
          // Alone on its line and still too wide: break the word.
          let cut = Math.max(1, rest.length - 1);
          while (cut > 1 && measure(rest.slice(0, cut), i) > width) cut--;
          push(rest.slice(0, cut), i);
          rest = rest.slice(cut);
          if (rest) newLine(true);
        }
      }
    });
  });
  lines.push(line);
  return lines;
}
