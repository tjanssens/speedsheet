// Following the link in a cell (Ctrl+click, or "Open link" in the context menu): web pages and
// mail addresses open in the browser or mail app, places in the workbook are selected. The
// engine decides where a link leads; links to files on disk are shown, not opened.
import { call, openUrl, type LinkTarget } from "./api";
import { app, grid } from "./app";
import { switchSheet } from "./book";
import { escapeHtml, toast } from "./ui";

export async function followLink(row: number, col: number) {
  const to = await call<LinkTarget | null>("follow_link", { sheet: app.sheet, row, col });
  if (!to) {
    toast("This cell has no link.");
    return;
  }
  if (to.kind === "web") {
    await openUrl(to.url);
    return;
  }
  if (to.kind === "other") {
    toast(`SpeedSheet only opens web and mail links. This one leads to ${escapeHtml(to.target)}`, 6000);
    return;
  }
  if (to.sheet !== app.sheet) switchSheet(to.sheet);
  if (to.view_row === null) {
    toast(`Row ${to.row + 1} is hidden by the filter.`);
    return;
  }
  grid.scroller.focus();
  grid.select({ row: to.view_row, col: to.col });
}
