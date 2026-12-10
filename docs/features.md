# SpeedSheet feature map

Every feature as the user sees it: how to reach it, where its code lives, and which tests cover
it. It is the shared vocabulary for agents and people ("the filter button" means the same thing
to everyone), the checklist the release test agent works through (see `docs/release-test.md`),
and a map of what has no test yet.

`e2e/features.spec.ts` keeps this file honest: every toolbar command (`data-cmd` in
`index.html`) and every engine command (`api.rs::dispatch`) must appear here in backticks, and
every file named here must exist. Adding a feature means adding a row.

UI code is in `src/`, engine code in `crates/speedsheet-core/src/`, core tests in
`crates/speedsheet-core/tests/`, UI tests in `e2e/` and `src/*.test.ts`.

## Files

| Feature | How | Code | Tests | Engine commands |
|---|---|---|---|---|
| Open a file (xlsx, xlsm, xls, xlsb, ods, csv, tsv) | toolbar `open`, Ctrl+O, drag a file onto the window, open with SpeedSheet | `src/files.ts`, `crates/speedsheet-core/src/io.rs` | `workbook.rs`, `corpus.rs`, `formatting.rs`, `smoke.spec.ts` | `open_file`, `book_info` |
| New workbook | toolbar `new`, Ctrl+N | `src/files.ts` | `ui-fuzz.spec.ts` (indirectly) | `new_book` |
| New window | Ctrl+Shift+N (desktop) | `src-tauri/src/lib.rs` | none | |
| Save, save as | toolbar `save`, `saveAs`, Ctrl+S, Ctrl+Shift+S | `src/files.ts`, `crates/speedsheet-core/src/io.rs` | `invariants.rs` (save/open keeps cells), `corpus.rs`, `feedback.rs` | `save_file` |
| Warning before saving would drop content | save over a file with charts, validation, ... | `src/files.ts` (`confirmLosses`), `Workbook::losses` | `corpus.rs`, `feedback.rs` | `save_file` |
| Macros kept (.xlsm) | open and save an .xlsm | `crates/speedsheet-core/src/io.rs` | `feedback.rs` | |
| Undo, redo | toolbar `undo`, `redo`, Ctrl+Z, Ctrl+Y, Ctrl+Shift+Z | `src/files.ts` (`cmdUndo`), `crates/speedsheet-core/src/workbook.rs` | `invariants.rs` (undo/redo restores everything), `regressions.spec.ts`, `smoke.spec.ts` | `undo`, `redo` |

## Moving and selecting

| Feature | How | Code | Tests | Engine commands |
|---|---|---|---|---|
| Move the cursor | arrows, Enter, Tab, Home, End, PageUp, PageDown | `src/keyboard.ts`, `src/grid.ts` | `ui-fuzz.spec.ts`, `cells.test.ts` | |
| Jump to the edge of the data | Ctrl+Arrow (Shift extends) | `crates/speedsheet-core/src/nav.rs`, `src/keyboard.ts` | `nav.rs`, `ui-fuzz.spec.ts` | `jump` |
| Go to an address | type it in the name box, Enter (sheet rows, also with a filter on) | `src/editing.ts`, `Sheet::view_row` | `smoke.spec.ts`, `regressions.spec.ts`, `feedback.rs` | `view_row` |
| Select cells, rows, columns, everything | click, Shift+click, drag, row/column headers, corner, Ctrl+A | `src/grid-mouse.ts`, `src/grid.ts` | `ui-fuzz.spec.ts` | |
| Walk through a selection | Enter/Tab inside a multi-cell selection | `src/cells.ts` (`advanceWithin`) | `cells.test.ts` | |
| Selection statistics | status bar: sum, average, min, max, count | `src/book.ts` (`updateStatus`), `crates/speedsheet-core/src/ops.rs` | none in the UI | `range_stats` |

## Editing

| Feature | How | Code | Tests | Engine commands |
|---|---|---|---|---|
| Type into a cell | type, F2, double-click; Enter/Tab/arrows commit, Escape cancels, Alt+Enter new line | `src/editing.ts` | `smoke.spec.ts`, `ui-fuzz.spec.ts` | `set_inputs`, `get_input` |
| Formula bar | click it, edit, Enter | `src/editing.ts` | `smoke.spec.ts` | `get_input` |
| Formulas (Excel functions, names, cross-sheet) | type `=...` | `crates/speedsheet-core/src/formula/` | `workbook.rs`, `invariants.rs`, `corpus.rs` (vs LibreOffice), `fuzz.rs`, `stress.rs` | |
| Formula help: colored references, point mode, autocomplete, argument hints | while typing a formula | `src/formula-edit.ts`, `src/formulaHelp.ts` | none | |
| Copy, cut, paste (refused over part of a merged cell) | Ctrl+C, Ctrl+X, Ctrl+V, context menu | `src/clipboard.ts`, `crates/speedsheet-core/src/ops.rs`, `Workbook::check_inputs` | `feedback.rs` (none in the UI) | `copy_range`, `paste` |
| Clear contents | Delete, Backspace, context menu | `src/clipboard.ts` | `workbook.rs`, `ui-fuzz.spec.ts` | `clear_range` |
| Fill handle | drag the square at the selection's corner; double-click fills down | `src/grid-mouse.ts`, `crates/speedsheet-core/src/fill.rs` | `workbook.rs`, `cells.test.ts` (`fillTarget`) | `fill`, `fill_auto` |

## Data

| Feature | How | Code | Tests | Engine commands |
|---|---|---|---|---|
| Sort | toolbar `sortAsc`, `sortDesc`, context menu, filter popover | `src/sort-filter.ts`, `crates/speedsheet-core/src/workbook.rs` | `workbook.rs`, `feedback.rs`, `formatting.rs` | `sort` |
| Filter buttons on the header row | toolbar `filter`, Ctrl+Shift+L | `src/sort-filter.ts` | `formatting.rs` | `toggle_autofilter` |
| Filter popover (values, conditions) | filter button on a column | `src/popover.ts`, `crates/speedsheet-core/src/filter.rs` | `workbook.rs` | `set_filter`, `column_values` |
| Clear all filters | toolbar `clearFilters` | `src/sort-filter.ts` | none | `set_filter` |
| Find | toolbar `find`, Ctrl+F, Enter/Shift+Enter, "all sheets" | `src/commands.ts`, `Workbook::find` | `workbook.rs` | `find` |

## Sheets, layout and looks

| Feature | How | Code | Tests | Engine commands |
|---|---|---|---|---|
| Sheet tabs: switch, add, rename, delete | click, +, double-click, right-click | `src/book.ts` | `workbook.rs`, `feedback.rs` | `add_sheet`, `rename_sheet`, `delete_sheet` |
| Column width, row height, autofit | drag a header border, double-click it | `src/grid-mouse.ts`, `src/commands.ts` | none in the UI | `set_col_width`, `set_row_height` |
| Excel formatting shown (fonts, fills, borders, number formats, merges, frozen panes, conditional formats) | open a formatted file | `src/grid-paint.ts`, `crates/speedsheet-core/src/style.rs`, `crates/speedsheet-core/src/layout.rs`, `crates/speedsheet-core/src/numfmt.rs` | `formatting.rs`, `screens.spec.ts` (screenshots) | `get_cells`, `get_styles`, `get_layout` |
| Fill color and text color of cells | toolbar `fillColor`, `textColor`, context menu: palette, "No fill"/"Automatic", "More colors…"; Ctrl+1 … Ctrl+9 fill with nine quick colors set up under "Quick colors…", Ctrl+0 (or "No colors") takes fill and text color off | `src/format.ts`, `src/palette.ts`, `src/popover.ts`, `Workbook::format` | `feedback.rs`, `invariants.rs` (undo, save keep colors), `palette.test.ts`, `regressions.spec.ts` | `set_format`, `get_styles` |
| Check boxes (form controls) | open a file with Developer > Check Box controls; click a box or its label to tick it (Ctrl+Z undoes); a box linked to a cell writes TRUE/FALSE there and follows that cell | `src/grid-controls.ts`, `src/grid-mouse.ts`, `crates/speedsheet-core/src/controls.rs`, `Workbook::toggle_checkbox` | `form.rs`, `controls.rs` (unit), `regressions.spec.ts`, `screens.spec.ts` (screenshots) | `toggle_checkbox`, `get_layout` |
| Rich text in cells (a bold or colored word inside the text) | open a file with it; typing the same text keeps it, other text replaces it | `src/rich-text.ts`, `src/grid-paint.ts`, `crates/speedsheet-core/src/rich.rs` | `form.rs`, `rich-text.test.ts`, `regressions.spec.ts` | `get_cells` |
| Links in cells: hyperlinks from the file (kept on save, they move with sorted rows), `=HYPERLINK(...)` and typed web or mail addresses | Ctrl+click (Cmd+click) a link cell, or right-click > "Open link"; hovering one says so. Web and mail links open in the browser or mail app, a place in the workbook is selected, links to files are only shown | `src/links.ts`, `src/grid-mouse.ts`, `crates/speedsheet-core/src/links.rs`, `crates/speedsheet-core/src/layout.rs` (reading), `crates/speedsheet-core/src/io.rs` (writing) | `feedback.rs`, `invariants.rs` (undo, save keep links), `links.rs` (unit), `regressions.spec.ts` | `follow_link`, `get_cells` |
| Print settings and tab colors kept (orientation, paper, scale, fit to page, margins, centering) | open and save; colored tabs show a bar in their color | `crates/speedsheet-core/src/page.rs`, `src/book.ts` (`renderTabs`) | `form.rs`, `corpus.rs` | `book_info` |
| Document properties kept (title, author, company, custom properties such as sensitivity labels) | open and save | `crates/speedsheet-core/src/docprops.rs` | `form.rs`, `docprops.rs` (unit), `corpus.rs` | |
| Theme: system, light, dark, light sheet | toolbar `theme` | `src/commands.ts` | `screens.spec.ts` (screenshots) | |
| Print | toolbar `print`, Ctrl+P | `src/commands.ts`, `crates/speedsheet-core/src/ops.rs` | none | `print_html` |

## Windows, feedback, updates

| Feature | How | Code | Tests | Engine commands |
|---|---|---|---|---|
| Same file in two windows, kept in sync, other window's cursor | open the file again, "Open here too" | `src/peers.ts`, `crates/speedsheet-core/src/shared.rs` | `shared.rs` | `find_open`, `set_presence`, `peers`, `close_view` |
| Feedback button; optional "Log in with GitHub" (device flow, token in the OS keychain) files it under the user's own account, otherwise the feedback proxy or a prefilled GitHub page | toolbar `feedback` | `src/feedback.ts`, `src/github-login.ts`, `src-tauri/src/github.rs`, `feedback-worker/` | `github.rs` (login, issue), `github-account.test.ts` | |
| Updates (the button and its messages name the running version) | toolbar `updates`, quietly at start | `src/updates.ts` | none | |

## No test yet

Formula help, copy/paste in the UI, column and row resizing, clear all filters, print, feedback,
updates and new window have no automated test. The release test agent checks them by hand
(`docs/release-test.md`); a bug found there gets a test first.
