//! The UI-facing API, independent of Tauri: one `dispatch` function that maps a command name
//! and JSON arguments onto speedsheet-core. The Tauri app routes its single `call` command here,
//! and the browser dev bridge (`examples/dev_bridge.rs`) does the same over HTTP.

use std::path::PathBuf;
use std::sync::Mutex;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};
use speedsheet_core::shared::{Hub, Presence};
use speedsheet_core::{io, ops, Change, FileFormat, Filter, Workbook};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetInfo {
    pub name: String,
    /// Rows in the current (possibly filtered) view.
    pub rows: usize,
    pub data_rows: usize,
    pub cols: usize,
    pub filter: Option<Filter>,
    pub header: bool,
    pub col_widths: Vec<Option<f32>>,
    /// Color of the sheet tab (0xRRGGBB).
    pub tab_color: Option<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookInfo {
    pub path: Option<String>,
    pub name: String,
    pub format: FileFormat,
    pub writable: bool,
    pub modified: bool,
    /// What saving over the opened file would remove (charts, data validation, ...).
    pub losses: Vec<String>,
    /// The workbook carries macros (.xlsm), so it can be saved as .xlsm.
    pub macros: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Number of cell formats: when it grows, the UI fetches them again (`get_styles`).
    pub styles: usize,
    pub sheets: Vec<SheetInfo>,
}

pub fn info(wb: &Workbook) -> BookInfo {
    BookInfo {
        path: wb.path.as_ref().map(|p| p.display().to_string()),
        name: wb
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Untitled".into()),
        format: wb.format,
        writable: io::can_save_in_place(wb),
        modified: wb.modified,
        losses: wb.losses.clone(),
        macros: wb.vba.is_some(),
        can_undo: wb.can_undo(),
        can_redo: wb.can_redo(),
        styles: wb.styles.len(),
        sheets: wb
            .sheets
            .iter()
            .map(|s| SheetInfo {
                name: s.name.clone(),
                rows: if s.view.is_some() { s.view_len() } else { s.extent().0 },
                data_rows: s.row_count(),
                cols: s.extent().1,
                filter: s.filter.clone(),
                header: s.autofilter.is_some() || s.filter.as_ref().map(|f| f.header).unwrap_or_else(|| ops::guess_header(s)),
                col_widths: s.col_widths.clone(),
                tab_color: s.tab_color,
            })
            .collect(),
    }
}

/// Layout of a sheet in view coordinates: what the grid needs besides cell contents.
fn layout(wb: &Workbook, sheet: usize) -> Json {
    let s = &wb.sheets[sheet];
    // Row heights as runs of [first view row, count, height px].
    let mut runs: Vec<(usize, usize, f32)> = Vec::new();
    let mut push = |vr: usize, h: f32| match runs.last_mut() {
        Some(last) if last.0 + last.1 == vr && last.2 == h => last.1 += 1,
        _ => runs.push((vr, 1, h)),
    };
    match &s.view {
        None => {
            for (r, h) in s.row_heights.iter().enumerate() {
                if let Some(h) = h {
                    push(r, *h);
                }
            }
        }
        Some(v) => {
            if !s.row_heights.is_empty() {
                for (vr, &r) in v.iter().enumerate() {
                    if let Some(h) = s.row_height(r as usize) {
                        push(vr, h);
                    }
                }
            }
        }
    }
    let merges: Vec<Json> = s
        .merges
        .iter()
        .filter_map(|m| {
            let v0 = s.view_row(m.r0 as usize)?;
            let v1 = s.view_row(m.r1 as usize)?;
            (v1 - v0 == (m.r1 - m.r0) as usize).then(|| json!({ "r0": v0, "c0": m.c0, "r1": v1, "c1": m.c1 }))
        })
        .collect();
    let autofilter = s
        .autofilter
        .and_then(|a| s.view_row(a.r0 as usize).map(|vr| json!({ "row": vr, "dataRow": a.r0, "c0": a.c0, "c1": a.c1 })));
    // Check boxes whose rows are in view: corners in view rows, and their state.
    let checkboxes: Vec<Json> = s
        .checkboxes
        .iter()
        .enumerate()
        .filter_map(|(i, b)| {
            let r0 = s.view_row(b.from.row as usize)?;
            let r1 = s.view_row(b.to.row as usize)?;
            Some(json!({
                "index": i,
                "r0": r0, "c0": b.from.col, "dx0": b.from.dx, "dy0": b.from.dy,
                "r1": r1, "c1": b.to.col, "dx1": b.to.dx, "dy1": b.to.dy,
                "label": b.label,
                "state": wb.checkbox_state(sheet, i),
            }))
        })
        .collect();
    json!({
        "checkboxes": checkboxes,
        "rowHeights": runs,
        "defaultRowHeight": s.default_row_height,
        "defaultColWidth": s.default_col_width,
        "merges": merges,
        "freeze": s.freeze,
        "autofilter": autofilter,
        "hideGrid": s.hide_grid,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EditResult {
    info: BookInfo,
    sheet: usize,
    /// View row of the first changed cell (None when hidden by a filter).
    row: Option<usize>,
    col: usize,
    recalculated: usize,
}

fn edit_result(wb: &Workbook, ch: Change) -> EditResult {
    let sheet = ch.sheet.min(wb.sheets.len() - 1);
    EditResult { row: wb.sheets[sheet].view_row(ch.row), info: info(wb), sheet, col: ch.col, recalculated: ch.recalculated }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rect {
    sheet: usize,
    r0: usize,
    c0: usize,
    r1: usize,
    c1: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct At {
    sheet: usize,
    row: usize,
    col: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SheetArg {
    sheet: usize,
}

fn args<T: DeserializeOwned>(v: Json) -> Result<T, String> {
    serde_json::from_value(v).map_err(|e| format!("bad arguments: {e}"))
}

fn ok<T: Serialize>(v: T) -> Result<Json, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

pub fn dispatch(wb: &mut Workbook, cmd: &str, a: Json) -> Result<Json, String> {
    let sheet_ok = |wb: &Workbook, s: usize| if s < wb.sheets.len() { Ok(()) } else { Err("no such sheet".to_string()) };
    match cmd {
        "open_file" => {
            #[derive(Deserialize)]
            struct A {
                path: String,
            }
            let A { path } = args(a)?;
            *wb = io::open(PathBuf::from(path).as_path()).map_err(e)?;
            ok(info(wb))
        }
        "new_book" => {
            *wb = Workbook::new();
            ok(info(wb))
        }
        "book_info" => ok(info(wb)),
        "save_file" => {
            #[derive(Deserialize)]
            struct A {
                path: Option<String>,
                sheet: usize,
                /// The user agreed to lose what `BookInfo::losses` lists.
                #[serde(default)]
                force: bool,
            }
            let A { path, sheet, force } = args(a)?;
            let target = match path {
                Some(p) => PathBuf::from(p),
                None => wb.path.clone().ok_or("no file name yet")?,
            };
            if force {
                io::save_anyway(wb, &target, sheet).map_err(e)?;
            } else {
                io::save(wb, &target, sheet).map_err(e)?;
            }
            ok(info(wb))
        }
        "get_cells" => {
            let r: Rect = args(a)?;
            sheet_ok(wb, r.sheet)?;
            ok(ops::block(wb, r.sheet, r.r0, r.r1, r.c0, r.c1))
        }
        "get_input" => {
            let At { sheet, row, col } = args(a)?;
            sheet_ok(wb, sheet)?;
            let sh = &wb.sheets[sheet];
            ok(sh.data_row(row).map(|r| sh.cell(r, col).input_text()).unwrap_or_default())
        }
        "set_inputs" => {
            #[derive(Deserialize)]
            struct A {
                sheet: usize,
                row: usize,
                col: usize,
                grid: Vec<Vec<String>>,
            }
            let A { sheet, row, col, grid } = args(a)?;
            let ch = wb.set_inputs(sheet, row, col, &grid).map_err(e)?;
            ok(edit_result(wb, ch))
        }
        "paste" => {
            // `internal` is set when the clipboard holds exactly what SpeedSheet copied last:
            // then the original inputs are pasted, with formulas shifted to the new position.
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Internal {
                row: usize,
                col: usize,
                inputs: Vec<Vec<String>>,
            }
            #[derive(Deserialize)]
            struct A {
                sheet: usize,
                row: usize,
                col: usize,
                text: String,
                internal: Option<Internal>,
                /// A cut: these cells are cleared first, once the paste is known to fit.
                cut: Option<Rect>,
            }
            let A { sheet, row, col, text, internal, cut } = args(a)?;
            let grid = match internal {
                Some(i) => ops::shift_inputs(&i.inputs, row as i64 - i.row as i64, col as i64 - i.col as i64),
                None => ops::parse_tsv(&text),
            };
            if let Some(r) = cut {
                wb.check_inputs(sheet, row, col, &grid).map_err(e)?;
                wb.clear(r.sheet, r.r0, r.c0, r.r1, r.c1).map_err(e)?;
            }
            let ch = wb.set_inputs(sheet, row, col, &grid).map_err(e)?;
            ok(edit_result(wb, ch))
        }
        "copy_range" => {
            let r: Rect = args(a)?;
            sheet_ok(wb, r.sheet)?;
            ok(ops::copy(wb, r.sheet, r.r0, r.c0, r.r1, r.c1))
        }
        "clear_range" => {
            let r: Rect = args(a)?;
            let ch = wb.clear(r.sheet, r.r0, r.c0, r.r1, r.c1).map_err(e)?;
            ok(edit_result(wb, ch))
        }
        "set_format" => {
            #[derive(Deserialize)]
            struct A {
                #[serde(flatten)]
                rect: Rect,
                change: speedsheet_core::style::FormatChange,
            }
            let A { rect: r, change } = args(a)?;
            let ch = wb.format(r.sheet, r.r0, r.c0, r.r1, r.c1, change).map_err(e)?;
            ok(edit_result(wb, ch))
        }
        "fill" => {
            #[derive(Deserialize)]
            struct R {
                r0: usize,
                c0: usize,
                r1: usize,
                c1: usize,
            }
            #[derive(Deserialize)]
            struct A {
                sheet: usize,
                src: R,
                dst: R,
            }
            let A { sheet, src, dst } = args(a)?;
            let ch = wb.fill(sheet, (src.r0, src.c0, src.r1, src.c1), (dst.r0, dst.c0, dst.r1, dst.c1)).map_err(e)?;
            ok(edit_result(wb, ch))
        }
        "fill_auto" => {
            let r: Rect = args(a)?;
            match wb.fill_down_auto(r.sheet, (r.r0, r.c0, r.r1, r.c1)).map_err(e)? {
                Some((end, ch)) => ok(json!({ "end": end, "result": edit_result(wb, ch) })),
                None => ok(Json::Null),
            }
        }
        "follow_link" => {
            // Ctrl+click on a cell: where its link leads (null: no link). A place in the workbook
            // comes with its view row too (null when a filter hides it).
            let At { sheet, row, col } = args(a)?;
            sheet_ok(wb, sheet)?;
            let link = wb.sheets[sheet].data_row(row).and_then(|r| wb.follow_link(sheet, r, col));
            let mut out = serde_json::to_value(&link).map_err(e)?;
            if let Some(speedsheet_core::links::Follow::Cell { sheet, row, .. }) = link {
                out["view_row"] = json!(wb.sheets.get(sheet).and_then(|s| s.view_row(row)));
            }
            ok(out)
        }
        "toggle_checkbox" => {
            #[derive(Deserialize)]
            struct A {
                sheet: usize,
                index: usize,
            }
            let A { sheet, index } = args(a)?;
            sheet_ok(wb, sheet)?;
            let ch = wb.toggle_checkbox(sheet, index).map_err(e)?;
            ok(edit_result(wb, ch))
        }
        "undo" => {
            let ch = wb.undo();
            ok(ch.map(|c| edit_result(wb, c)))
        }
        "redo" => {
            let ch = wb.redo();
            ok(ch.map(|c| edit_result(wb, c)))
        }
        "sort" => {
            #[derive(Deserialize)]
            struct A {
                sheet: usize,
                col: usize,
                ascending: bool,
                header: bool,
            }
            let A { sheet, col, ascending, header } = args(a)?;
            let ch = wb.sort(sheet, col, ascending, header).map_err(e)?;
            ok(edit_result(wb, ch))
        }
        "set_filter" => {
            #[derive(Deserialize)]
            struct A {
                sheet: usize,
                filter: Option<Filter>,
            }
            let A { sheet, filter } = args(a)?;
            wb.set_filter(sheet, filter).map_err(e)?;
            ok(info(wb))
        }
        "column_values" => {
            #[derive(Deserialize)]
            struct A {
                sheet: usize,
                col: usize,
                header: bool,
            }
            let A { sheet, col, header } = args(a)?;
            sheet_ok(wb, sheet)?;
            let (values, truncated) = speedsheet_core::filter::column_values(&wb.sheets[sheet], col, header, 10_000);
            ok(json!({ "values": values, "truncated": truncated }))
        }
        "find" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                query: String,
                sheet: usize,
                row: usize,
                col: usize,
                backwards: bool,
                all_sheets: bool,
            }
            let A { query, sheet, row, col, backwards, all_sheets } = args(a)?;
            sheet_ok(wb, sheet)?;
            ok(wb.find(&query, sheet, row, col, backwards, all_sheets))
        }
        "jump" => {
            // Ctrl+Arrow: where the cursor lands, by the data (see core::nav::jump).
            #[derive(Deserialize)]
            struct A {
                sheet: usize,
                row: usize,
                col: usize,
                dr: i32,
                dc: i32,
            }
            let A { sheet, row, col, dr, dc } = args(a)?;
            sheet_ok(wb, sheet)?;
            let (row, col) = speedsheet_core::nav::jump(&wb.sheets[sheet], row, col, dr, dc);
            ok(json!({ "row": row, "col": col }))
        }
        "view_row" => {
            // The name box: where a sheet row is in the (filtered) view, null when it is hidden.
            #[derive(Deserialize)]
            struct A {
                sheet: usize,
                row: usize,
            }
            let A { sheet, row } = args(a)?;
            sheet_ok(wb, sheet)?;
            ok(wb.sheets[sheet].view_row(row))
        }
        "range_stats" => {
            let r: Rect = args(a)?;
            sheet_ok(wb, r.sheet)?;
            ok(ops::stats(&wb.sheets[r.sheet], r.r0, r.c0, r.r1, r.c1))
        }
        "add_sheet" => {
            wb.add_sheet(None);
            ok(info(wb))
        }
        "rename_sheet" => {
            #[derive(Deserialize)]
            struct A {
                sheet: usize,
                name: String,
            }
            let A { sheet, name } = args(a)?;
            wb.rename_sheet(sheet, name).map_err(e)?;
            ok(info(wb))
        }
        "delete_sheet" => {
            let SheetArg { sheet } = args(a)?;
            wb.delete_sheet(sheet).map_err(e)?;
            ok(info(wb))
        }
        "set_col_width" => {
            #[derive(Deserialize)]
            struct A {
                sheet: usize,
                col: usize,
                width: f32,
            }
            let A { sheet, col, width } = args(a)?;
            sheet_ok(wb, sheet)?;
            wb.sheets[sheet].set_col_width(col, Some(width));
            wb.modified = true;
            ok(())
        }
        "toggle_autofilter" => {
            // Excel's Data > Filter: turn the filter buttons off, or on for the selection (when it
            // spans several rows) or else the block of filled cells around the active cell.
            #[derive(Deserialize)]
            struct A {
                sheet: usize,
                r0: usize,
                c0: usize,
                r1: usize,
                c1: usize,
            }
            let A { sheet, r0, c0, r1, c1 } = args(a)?;
            sheet_ok(wb, sheet)?;
            let sh = &wb.sheets[sheet];
            let area = if sh.autofilter.is_some() {
                None
            } else {
                let d0 = sh.data_row(r0).ok_or("no such row")?;
                let d1 = sh.data_row(r1).unwrap_or(d0);
                Some(if d1 > d0 {
                    speedsheet_core::layout::Area { r0: d0 as u32, c0: c0 as u32, r1: d1 as u32, c1: c1 as u32 }
                } else {
                    let mut a = sh.current_region(d0, c0);
                    if c1 > c0 {
                        (a.c0, a.c1) = (c0 as u32, c1 as u32);
                    }
                    a
                })
            };
            wb.set_autofilter(sheet, area).map_err(e)?;
            ok(info(wb))
        }
        "set_row_height" => {
            #[derive(Deserialize)]
            struct A {
                sheet: usize,
                row: usize,
                height: Option<f32>,
            }
            let A { sheet, row, height } = args(a)?;
            sheet_ok(wb, sheet)?;
            let sh = &mut wb.sheets[sheet];
            let r = sh.data_row(row).ok_or("no such row")?;
            sh.set_row_height(r, height);
            wb.modified = true;
            ok(())
        }
        "get_styles" => ok(json!({ "styles": wb.styles, "dxfs": wb.dxfs })),
        "get_layout" => {
            let SheetArg { sheet } = args(a)?;
            sheet_ok(wb, sheet)?;
            ok(layout(wb, sheet))
        }
        "print_html" => {
            let r: Rect = args(a)?;
            sheet_ok(wb, r.sheet)?;
            let (html, rows, truncated) = ops::print_html(wb, r.sheet, r.r0, r.c0, r.r1, r.c1, 20_000);
            ok(json!({ "html": html, "rows": rows, "truncated": truncated }))
        }
        other => Err(format!("unknown command {other}")),
    }
}

// ---------------------------------------------------------------- windows on shared documents

/// Commands that change the document: after one of these the other windows on the same
/// document are told to refresh.
const CHANGES_DOC: &[&str] = &[
    "save_file",
    "set_inputs",
    "paste",
    "clear_range",
    "set_format",
    "fill",
    "fill_auto",
    "toggle_checkbox",
    "undo",
    "redo",
    "sort",
    "set_filter",
    "add_sheet",
    "rename_sheet",
    "delete_sheet",
    "set_col_width",
    "set_row_height",
];

/// A message for one window.
#[derive(Debug)]
pub struct Event {
    pub to: String,
    /// `doc-changed` (payload: `{ by, cmd, info }`) or `peers` (payload: [`speedsheet_core::shared::Peers`]).
    pub name: &'static str,
    pub payload: Json,
}

/// The result of a command plus the messages it causes for other windows.
pub struct Reply {
    pub value: Json,
    pub events: Vec<Event>,
}

fn lock_hub(hub: &Mutex<Hub>) -> Result<std::sync::MutexGuard<'_, Hub>, String> {
    hub.lock().map_err(|_| "internal error: state lock poisoned".to_string())
}

/// `peers` events for every listed window, telling each who else is on its document.
fn peer_events(hub: &Hub, views: impl IntoIterator<Item = String>) -> Vec<Event> {
    views
        .into_iter()
        .map(|v| Event { payload: serde_json::to_value(hub.peers(&v)).unwrap_or(Json::Null), name: "peers", to: v })
        .collect()
}

/// Like [`dispatch`], for the window `view` of an app where several windows can each show a
/// document, and two windows on the same file share one document. Handles opening (with the
/// "already open" check), cursors and closing; everything else goes to [`dispatch`] on the
/// window's document.
pub fn dispatch_view(hub: &Mutex<Hub>, view: &str, cmd: &str, a: Json) -> Result<Reply, String> {
    let reply = |value: Json, events: Vec<Event>| Ok(Reply { value, events });
    match cmd {
        "find_open" => {
            // Which other window has this file open, if any: `{ view, name }` or null.
            #[derive(Deserialize)]
            struct A {
                path: String,
            }
            let A { path } = args(a)?;
            let path = PathBuf::from(path);
            let other = lock_hub(hub)?.views_with_file(&path, view).into_iter().next();
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            reply(other.map_or(Json::Null, |v| json!({ "view": v, "name": name })), Vec::new())
        }
        "open_file" => {
            // With `shared`, a file another window has open is not loaded again: this window
            // joins that window's document, so both show and edit the same workbook.
            #[derive(Deserialize)]
            struct A {
                path: String,
                #[serde(default)]
                shared: bool,
            }
            let A { path, shared } = args(a)?;
            let path = PathBuf::from(path);
            if shared {
                let mut h = lock_hub(hub)?;
                let other = h.views_with_file(&path, view).into_iter().next();
                if let Some(old_peers) = other.and_then(|o| h.attach_shared(view, &o)) {
                    let doc = h.doc(view);
                    let mut targets = old_peers;
                    targets.extend(h.peers_of(view));
                    let events = peer_events(&h, targets);
                    drop(h);
                    let wb = doc.lock().map_err(|_| "internal error: document lock poisoned")?;
                    return reply(ok(info(&wb))?, events);
                }
                // That window closed meanwhile: load the file as usual.
            }
            // Load without holding any lock, so other windows stay responsive.
            let wb = io::open(&path).map_err(e)?;
            let value = ok(info(&wb))?;
            let mut h = lock_hub(hub)?;
            let old_peers = h.attach_new(view, wb);
            reply(value, peer_events(&h, old_peers))
        }
        "new_book" => {
            let wb = Workbook::new();
            let value = ok(info(&wb))?;
            let mut h = lock_hub(hub)?;
            let old_peers = h.attach_new(view, wb);
            reply(value, peer_events(&h, old_peers))
        }
        "set_presence" => {
            #[derive(Deserialize)]
            struct A {
                presence: Option<Presence>,
            }
            let A { presence } = args(a)?;
            let mut h = lock_hub(hub)?;
            h.set_presence(view, presence);
            let peers = h.peers_of(view);
            reply(Json::Null, peer_events(&h, peers))
        }
        "peers" => {
            let mut h = lock_hub(hub)?;
            h.doc(view);
            reply(ok(h.peers(view))?, Vec::new())
        }
        "close_view" => {
            let mut h = lock_hub(hub)?;
            let old_peers = h.detach(view);
            reply(Json::Null, peer_events(&h, old_peers))
        }
        _ => {
            let (doc, shared) = {
                let mut h = lock_hub(hub)?;
                (h.doc(view), !h.peers_of(view).is_empty())
            };
            let changes = CHANGES_DOC.contains(&cmd);
            let (value, book, path) = {
                let mut wb = doc.lock().map_err(|_| "internal error: document lock poisoned")?;
                let value = dispatch(&mut wb, cmd, a)?;
                let book = (changes && shared).then(|| info(&wb));
                let path = (cmd == "save_file").then(|| wb.path.clone());
                (value, book, path)
            };
            if let Some(path) = path {
                lock_hub(hub)?.set_path(view, path.as_deref());
            }
            let Some(book) = book else { return reply(value, Vec::new()) };
            let payload = json!({ "by": view, "cmd": cmd, "info": book });
            let peers = lock_hub(hub)?.peers_of(view);
            let events = peers.into_iter().map(|to| Event { to, name: "doc-changed", payload: payload.clone() }).collect();
            reply(value, events)
        }
    }
}
