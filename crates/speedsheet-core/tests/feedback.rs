//! Regression tests for reported bugs: each test reproduces the reported scenario.

use speedsheet_core::links::Follow;
use speedsheet_core::{formula, DefinedName, Value, Workbook};

fn wb_with(rows: &[&[&str]]) -> Workbook {
    let mut wb = Workbook::new();
    let grid: Vec<Vec<String>> = rows.iter().map(|r| r.iter().map(|s| s.to_string()).collect()).collect();
    wb.set_inputs(0, 0, 0, &grid).unwrap();
    wb
}

fn show(wb: &Workbook, sheet: usize, r: usize, c: usize) -> String {
    wb.sheets[sheet].value(r, c).display()
}

fn set(wb: &mut Workbook, sheet: usize, r: usize, c: usize, input: &str) {
    wb.set_inputs(sheet, r, c, &[vec![input.to_string()]]).unwrap();
}

fn name(n: &str, f: &str) -> DefinedName {
    DefinedName { name: n.into(), formula: f.into(), hidden: false }
}

// ---- Renaming a sheet keeps formulas pointing at it.

#[test]
fn rename_sheet_updates_formulas() {
    let mut wb = wb_with(&[&["5"]]);
    let s2 = wb.add_sheet(Some("Report".into()));
    set(&mut wb, s2, 0, 0, "=Sheet1!A1*2");
    set(&mut wb, s2, 1, 0, "=SUM('Sheet1'!A1:A3)");
    assert_eq!(show(&wb, s2, 0, 0), "10");
    wb.rename_sheet(0, "Data".into()).unwrap();
    assert_eq!(wb.sheets[s2].cell(0, 0).input_text(), "=Data!A1*2");
    assert_eq!(wb.sheets[s2].cell(1, 0).input_text(), "=SUM(Data!A1:A3)");
    set(&mut wb, 0, 0, 0, "7");
    assert_eq!(show(&wb, s2, 0, 0), "14", "the formula must follow the renamed sheet");
    assert_eq!(show(&wb, s2, 1, 0), "7");

    wb.undo(); // A1 back to 5
    wb.undo(); // rename back
    assert_eq!(wb.sheets[0].name, "Sheet1");
    assert_eq!(wb.sheets[s2].cell(0, 0).input_text(), "=Sheet1!A1*2");
    assert_eq!(show(&wb, s2, 0, 0), "10");
    wb.redo();
    assert_eq!(wb.sheets[s2].cell(0, 0).input_text(), "=Data!A1*2");
    assert_eq!(show(&wb, s2, 0, 0), "10");
}

#[test]
fn rename_sheet_resolves_dangling_refs_and_quotes() {
    let mut wb = wb_with(&[&["3"]]);
    // A reference to a sheet that does not exist yet.
    set(&mut wb, 0, 1, 0, "='My Data'!A1+1");
    assert_eq!(show(&wb, 0, 1, 0), "#REF!");
    let s2 = wb.add_sheet(Some("Tmp".into()));
    set(&mut wb, s2, 0, 0, "41");
    set(&mut wb, 0, 2, 0, "=Tmp!A1");
    wb.rename_sheet(s2, "My Data".into()).unwrap();
    assert_eq!(wb.sheets[0].cell(2, 0).input_text(), "='My Data'!A1");
    assert_eq!(show(&wb, 0, 1, 0), "42", "a dangling reference resolves once the sheet exists");
    wb.undo();
    assert_eq!(show(&wb, 0, 1, 0), "#REF!");
    assert_eq!(wb.sheets[0].cell(2, 0).input_text(), "=Tmp!A1");
}

#[test]
fn rename_sheet_updates_defined_names() {
    let mut wb = wb_with(&[&["x", "0.21"]]);
    wb.names.push(name("Rate", "Sheet1!$B$1"));
    set(&mut wb, 0, 1, 0, "=Rate*100");
    wb.rename_sheet(0, "Config".into()).unwrap();
    assert_eq!(wb.names[0].formula, "Config!$B$1");
    set(&mut wb, 0, 0, 1, "0.06");
    assert_eq!(show(&wb, 0, 1, 0), "6");
    wb.undo();
    wb.undo();
    assert_eq!(wb.names[0].formula, "Sheet1!$B$1");
}

// ---- Defined names.

#[test]
fn defined_names_evaluate_and_update() {
    let mut wb = Workbook::new();
    wb.names.push(name("Rate", "Sheet1!$B$1"));
    wb.names.push(name("Sales", "Sheet1!$A$1:$A$3"));
    wb.names.push(name("Vat", "0.21"));
    wb.names.push(name("Twice", "Rate*2"));
    let grid: Vec<Vec<String>> =
        [["1", "0.5"], ["2", ""], ["3", ""]].iter().map(|r| r.iter().map(|s| s.to_string()).collect()).collect();
    wb.set_inputs(0, 0, 0, &grid).unwrap();
    set(&mut wb, 0, 0, 2, "=Rate*100");
    set(&mut wb, 0, 1, 2, "=SUM(Sales)");
    set(&mut wb, 0, 2, 2, "=vat*100");
    set(&mut wb, 0, 3, 2, "=Twice");
    set(&mut wb, 0, 4, 2, "=Missing*2");
    assert_eq!(show(&wb, 0, 0, 2), "50");
    assert_eq!(show(&wb, 0, 1, 2), "6");
    assert_eq!(show(&wb, 0, 2, 2), "21", "names are case-insensitive");
    assert_eq!(show(&wb, 0, 3, 2), "1");
    assert_eq!(show(&wb, 0, 4, 2), "#NAME?");
    // Editing a cell a name points at recalculates formulas using the name.
    set(&mut wb, 0, 0, 1, "0.25");
    assert_eq!(show(&wb, 0, 0, 2), "25");
    assert_eq!(show(&wb, 0, 3, 2), "0.5");
    set(&mut wb, 0, 1, 0, "20");
    assert_eq!(show(&wb, 0, 1, 2), "24");
}

#[test]
fn sheet_local_names_win_and_name_cycles_stop() {
    let mut wb = wb_with(&[&["1"]]);
    let s2 = wb.add_sheet(Some("Two".into()));
    wb.names.push(name("Level", "1"));
    wb.sheets[s2].names.push(name("Level", "2"));
    wb.names.push(name("Loop", "Loop+1"));
    set(&mut wb, 0, 0, 1, "=Level");
    set(&mut wb, s2, 0, 0, "=Level");
    set(&mut wb, 0, 0, 2, "=Loop");
    assert_eq!(show(&wb, 0, 0, 1), "1");
    assert_eq!(show(&wb, s2, 0, 0), "2");
    assert_eq!(show(&wb, 0, 0, 2), "#NAME?");
}

#[test]
fn names_from_file_recalculate_on_load() {
    // A formula without a cached value (as written by scripts) is computed with the names known.
    let mut sheet = speedsheet_core::Sheet::from_rows(
        "Sheet1",
        vec![vec![
            speedsheet_core::Cell::from_value(Value::Number(4.0)),
            speedsheet_core::Cell::formula("Base*10", Value::Empty),
        ]],
    );
    sheet.names.push(name("Base", "Sheet1!$A$1"));
    let wb = Workbook::from_sheets(vec![sheet], speedsheet_core::FileFormat::Xlsx);
    assert_eq!(show(&wb, 0, 0, 1), "40");
}

// ---- Undo after a sort restores formulas the sort turned into #REF!.

#[test]
fn undo_sort_restores_ref_errors() {
    let mut wb = wb_with(&[&["b", "x"], &["a", "=A1"]]);
    assert_eq!(show(&wb, 0, 1, 1), "b");
    wb.sort(0, 0, true, false).unwrap();
    // Row "a" moved to the top: its reference to the row above fell off the sheet.
    assert_eq!(wb.sheets[0].cell(0, 1).input_text(), "=#REF!");
    assert_eq!(show(&wb, 0, 0, 1), "#REF!");
    wb.undo();
    assert_eq!(wb.sheets[0].cell(1, 1).input_text(), "=A1");
    assert_eq!(show(&wb, 0, 1, 1), "b");
    wb.redo();
    assert_eq!(wb.sheets[0].cell(0, 1).input_text(), "=#REF!");
    assert_eq!(show(&wb, 0, 0, 1), "#REF!");
    wb.undo();
    assert_eq!(wb.sheets[0].cell(1, 1).input_text(), "=A1");
}

#[test]
fn sort_recalculates_formula_that_became_ref_error() {
    let mut wb = wb_with(&[&["name", "qty", "x2"], &["b", "2", "=B2*2"], &["a", "5", "=B3*2"], &["c", "1", "=SUM(B2:B4)"]]);
    assert_eq!(show(&wb, 0, 3, 2), "8");
    wb.sort(0, 0, false, false).unwrap();
    // "c" moved from row 4 to row 2, so SUM(B2:B4) shifted to rows 0..2 and lost its first row.
    let r = (0..4).find(|&r| show(&wb, 0, r, 0) == "c").unwrap();
    assert!(wb.sheets[0].cell(r, 2).input_text().contains("#REF!"));
    assert_eq!(show(&wb, 0, r, 2), "#REF!", "the stale value must not survive");
    wb.undo();
    assert_eq!(wb.sheets[0].cell(3, 2).input_text(), "=SUM(B2:B4)");
    assert_eq!(show(&wb, 0, 3, 2), "8");
}

// ---- Long dependency chains are not reported as circular.

#[test]
fn long_upward_chain_is_not_a_cycle() {
    const N: usize = 25_000;
    let mut grid: Vec<Vec<String>> = (0..N - 1).map(|r| vec![format!("=A{}+1", r + 2)]).collect();
    grid.push(vec!["1".into()]);
    let mut wb = Workbook::new();
    wb.set_inputs(0, 0, 0, &grid).unwrap();
    assert_eq!(show(&wb, 0, 0, 0), N.to_string());
    set(&mut wb, 0, N - 1, 0, "101");
    assert_eq!(show(&wb, 0, 0, 0), (N + 100).to_string());
}

#[test]
fn long_chain_on_load_is_not_a_cycle() {
    use speedsheet_core::{Cell, Sheet};
    const N: usize = 30_000;
    let mut rows: Vec<Vec<Cell>> = (0..N - 1).map(|r| vec![Cell::formula(&format!("A{}*1+1", r + 2), Value::Empty)]).collect();
    rows.push(vec![Cell::from_value(Value::Number(0.0))]);
    let wb = Workbook::from_sheets(vec![Sheet::from_rows("Sheet1", rows)], speedsheet_core::FileFormat::Xlsx);
    assert_eq!(show(&wb, 0, 0, 0), (N - 1).to_string());
}

#[test]
fn real_cycles_are_still_reported() {
    let mut wb = wb_with(&[&["=B1", "=A1", "=A1+1", "=IFERROR(A1,7)", "=D2"], &["", "", "", "=D2+1"]]);
    assert_eq!(show(&wb, 0, 0, 0), "#CYCLE!");
    assert_eq!(show(&wb, 0, 0, 1), "#CYCLE!");
    assert_eq!(show(&wb, 0, 0, 2), "#CYCLE!", "depends on a cycle");
    assert_eq!(show(&wb, 0, 0, 3), "7");
    assert_eq!(show(&wb, 0, 1, 3), "#CYCLE!", "a formula reading itself");
    assert_eq!(show(&wb, 0, 0, 4), "#CYCLE!");
    // Breaking the cycle fixes everything downstream.
    set(&mut wb, 0, 0, 1, "5");
    assert_eq!(show(&wb, 0, 0, 0), "5");
    assert_eq!(show(&wb, 0, 0, 2), "6");
    assert_eq!(show(&wb, 0, 0, 3), "5");
}

// ---- TODAY() and NOW() use local time.

#[test]
fn today_uses_the_local_date() {
    let wb = Workbook::new();
    let serial = |src: &str| match wb.evaluate(0, src) {
        Value::Number(n) | Value::Date(n) => n,
        v => panic!("{src}: {v:?}"),
    };
    // 2026-11-27 23:13 UTC is 00:13 on the 28th in Brussels (UTC+1 in winter).
    let unix = 1_795_821_180.0; // 2026-11-27T23:13:00Z
    assert_eq!(formula::serial_from_unix(unix, 0).floor(), serial("=DATE(2026,11,27)"));
    assert_eq!(formula::serial_from_unix(unix, 3600).floor(), serial("=DATE(2026,11,28)"));
    // Summer time: 2026-07-01 23:30 UTC is 01:30 on July 2nd at UTC+2.
    let unix = 1_782_948_600.0; // 2026-07-01T23:30:00Z
    assert_eq!(formula::serial_from_unix(unix, 7200).floor(), serial("=DATE(2026,7,2)"));
    // And TODAY() agrees with the system's local calendar date (the one place a test reads the clock).
    #[allow(clippy::disallowed_methods)]
    let today = chrono::Local::now().date_naive();
    let expect = serial(&format!(
        "=DATE({},{},{})",
        chrono::Datelike::year(&today),
        chrono::Datelike::month(&today),
        chrono::Datelike::day(&today)
    ));
    let got = serial("=TODAY()");
    // Allow for the test running across midnight.
    assert!(got == expect || got == expect + 1.0, "TODAY()={got}, local date={expect}");
}

// ---- Saving never silently drops what SpeedSheet cannot keep.

fn zip_entry(path: &std::path::Path, name: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut f = z.by_name(name).ok()?;
    let mut v = Vec::new();
    f.read_to_end(&mut v).unwrap();
    Some(v)
}

/// The reported file: a named range, a drop-down list, a hyperlink and a note (plus a chart).
/// Hyperlinks are kept since issue #37; the others are still warned about.
fn rich_file(path: &std::path::Path) {
    use rust_xlsxwriter::{Chart, DataValidation, Formula, Note, Workbook as X};
    let mut x = X::new();
    let ws = x.add_worksheet();
    ws.write_number(0, 1, 0.21).unwrap();
    ws.write_formula(1, 0, Formula::new("=Rate*100").set_result("21")).unwrap();
    ws.add_data_validation(2, 0, 9, 0, &DataValidation::new().allow_list_strings(&["yes", "no"]).unwrap()).unwrap();
    ws.write_url(3, 1, "https://example.com").unwrap();
    ws.insert_note(0, 1, &Note::new("the VAT rate")).unwrap();
    let mut chart = Chart::new_column();
    chart.add_series().set_values("Sheet1!$B$1:$B$3");
    ws.insert_chart(5, 3, &chart).unwrap();
    x.define_name("Rate", "=Sheet1!$B$1").unwrap();
    x.save(path).unwrap();
}

#[test]
fn saving_over_a_file_with_unkept_features_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("rich.xlsx");
    rich_file(&p);
    let mut wb = speedsheet_core::io::open(&p).unwrap();
    for what in ["Data validation (drop-down lists)", "Notes (comments)", "Charts"] {
        assert!(wb.losses.iter().any(|l| l == what), "{what} missing from {:?}", wb.losses);
    }
    assert!(!wb.losses.iter().any(|l| l.contains("yperlink")), "hyperlinks are kept: {:?}", wb.losses);
    assert!(!wb.losses.iter().any(|l| l.contains("name")), "defined names are kept: {:?}", wb.losses);
    assert!(speedsheet_core::io::can_save_in_place(&wb));
    let before = std::fs::read(&p).unwrap();
    set(&mut wb, 0, 0, 0, "edit");
    match speedsheet_core::io::save(&mut wb, &p, 0) {
        Err(speedsheet_core::Error::WouldLoseData(l)) => assert_eq!(l, wb.losses),
        other => panic!("expected WouldLoseData, got {other:?}"),
    }
    assert_eq!(std::fs::read(&p).unwrap(), before, "the original file is untouched");
    // A copy is fine: the original keeps everything.
    let copy = dir.path().join("copy.xlsx");
    speedsheet_core::io::save(&mut wb, &copy, 0).unwrap();
    assert!(wb.losses.is_empty(), "the copy holds exactly what the workbook does");
    // Overwriting after the user agreed works too.
    let mut wb = speedsheet_core::io::open(&p).unwrap();
    speedsheet_core::io::save_anyway(&mut wb, &p, 0).unwrap();
    assert!(speedsheet_core::io::open(&p).unwrap().losses.is_empty());
}

#[test]
fn defined_names_survive_open_and_save() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("rich.xlsx");
    rich_file(&p);
    let mut wb = speedsheet_core::io::open(&p).unwrap();
    assert_eq!(wb.names, vec![name("Rate", "Sheet1!$B$1")]);
    assert_eq!(show(&wb, 0, 1, 0), "21", "=Rate*100 evaluates");
    set(&mut wb, 0, 0, 1, "0.06");
    assert_eq!(show(&wb, 0, 1, 0), "6", "and follows its cell");
    wb.sheets[0].names.push(name("Local", "Sheet1!$B$1*2"));
    let copy = dir.path().join("copy.xlsx");
    speedsheet_core::io::save(&mut wb, &copy, 0).unwrap();
    let back = speedsheet_core::io::open(&copy).unwrap();
    assert_eq!(back.names, vec![name("Rate", "Sheet1!$B$1")]);
    assert_eq!(back.sheets[0].names, vec![name("Local", "Sheet1!$B$1*2")]);
    assert_eq!(back.sheets[0].cell(1, 0).input_text(), "=Rate*100");
    assert_eq!(show(&back, 0, 1, 0), "6");
}

#[test]
fn xlsm_keeps_its_macros() {
    use rust_xlsxwriter::Workbook as X;
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("vbaProject.bin");
    let project = b"\xd0\xcf\x11\xe0 not a real VBA project, just bytes to carry".to_vec();
    std::fs::write(&bin, &project).unwrap();
    let p = dir.path().join("macros.xlsm");
    let mut x = X::new();
    x.add_vba_project(&bin).unwrap();
    x.set_vba_name("MyBook").unwrap();
    x.add_worksheet().set_vba_name("DataSheet").unwrap().write_number(0, 0, 1.0).unwrap();
    x.save(&p).unwrap();

    let mut wb = speedsheet_core::io::open(&p).unwrap();
    assert!(wb.losses.is_empty(), "{:?}", wb.losses);
    assert!(speedsheet_core::io::can_save_in_place(&wb));
    set(&mut wb, 0, 0, 0, "2");
    speedsheet_core::io::save(&mut wb, &p, 0).unwrap();
    let types = String::from_utf8(zip_entry(&p, "[Content_Types].xml").unwrap()).unwrap();
    assert!(types.contains("application/vnd.ms-excel.sheet.macroEnabled.main+xml"), "{types}");
    assert_eq!(zip_entry(&p, "xl/vbaProject.bin").unwrap(), project);
    let wbxml = String::from_utf8(zip_entry(&p, "xl/workbook.xml").unwrap()).unwrap();
    assert!(wbxml.contains("codeName=\"MyBook\""), "{wbxml}");
    let sheet = String::from_utf8(zip_entry(&p, "xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(sheet.contains("codeName=\"DataSheet\""), "{sheet}");
    assert_eq!(speedsheet_core::io::open(&p).unwrap().sheets[0].value(0, 0), &Value::Number(2.0));

    // Saved as .xlsx: a plain workbook without macros.
    let plain = dir.path().join("plain.xlsx");
    speedsheet_core::io::save(&mut wb, &plain, 0).unwrap();
    let types = String::from_utf8(zip_entry(&plain, "[Content_Types].xml").unwrap()).unwrap();
    assert!(!types.contains("macroEnabled"));
    assert!(zip_entry(&plain, "xl/vbaProject.bin").is_none());
}

#[test]
fn xlsm_without_macros_is_never_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = wb_with(&[&["1"]]);
    let p = dir.path().join("new.xlsm");
    assert!(matches!(speedsheet_core::io::save(&mut wb, &p, 0), Err(speedsheet_core::Error::Unsupported(_))));
    assert!(!p.exists());
    // An .xlsx that pretends to have macros is not trusted either.
    let x = dir.path().join("t.xltx");
    assert!(speedsheet_core::io::save(&mut wb, &x, 0).is_err());
}

#[test]
fn hidden_sheets_are_reported_and_rich_text_is_kept() {
    use rust_xlsxwriter::{Format, Workbook as X};
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("t.xlsx");
    let mut x = X::new();
    let bold = Format::new().set_bold();
    x.add_worksheet().write_rich_string(0, 0, &[(&bold, "bold"), (&Format::default(), " plain")]).unwrap();
    x.add_worksheet().set_hidden(true);
    x.add_worksheet().protect();
    x.save(&p).unwrap();
    let wb = speedsheet_core::io::open(&p).unwrap();
    assert_eq!(wb.losses, ["Hidden sheets (they will show)", "Sheet protection"]);
    assert!(matches!(wb.sheets[0].cell(0, 0), speedsheet_core::Cell::Rich(r) if r.text() == "bold plain"));
    // A plain file has nothing to lose.
    let q = dir.path().join("plain.xlsx");
    let mut plain = wb_with(&[&["1", "=A1*2"]]);
    speedsheet_core::io::save(&mut plain, &q, 0).unwrap();
    assert!(speedsheet_core::io::open(&q).unwrap().losses.is_empty());
}

#[test]
fn search_counts_characters_whose_lowercase_is_longer() {
    // "İ" lowercases to two characters. SEARCH used the byte offset in the lowercased text to
    // slice the original: a wrong position, or a crash when the offset ran past the end.
    let mut wb = wb_with(&[&["İİx", "İx"]]);
    set(&mut wb, 0, 1, 0, "=SEARCH(\"x\",A1)");
    set(&mut wb, 0, 1, 1, "=SEARCH(\"X\",B1)");
    set(&mut wb, 0, 1, 2, "=SEARCH(\"i\",A1)");
    set(&mut wb, 0, 1, 3, "=FIND(\"x\",A1)");
    assert_eq!(show(&wb, 0, 1, 0), "3");
    assert_eq!(show(&wb, 0, 1, 1), "2");
    assert_eq!(show(&wb, 0, 1, 2), "1");
    assert_eq!(show(&wb, 0, 1, 3), "3");
}

// ---- Issue #28: "ik kan de kleuren van een cel niet wijzigen" (cell colors could not be changed).

fn style_of(wb: &Workbook, sheet: usize, r: usize, c: usize) -> speedsheet_core::style::CellStyle {
    wb.styles[wb.sheets[sheet].style_id(r, c) as usize].clone()
}

#[test]
fn cell_fill_and_text_color_can_be_changed() {
    use speedsheet_core::style::FormatChange;
    let mut wb = wb_with(&[&["a", "b"], &["c", "d"]]);
    wb.format(0, 0, 0, 1, 1, FormatChange::Fill(Some(0xFFFF00))).unwrap();
    wb.format(0, 0, 0, 0, 0, FormatChange::Color(Some(0xC00000))).unwrap();
    assert_eq!(style_of(&wb, 0, 0, 0).fill, Some(0xFFFF00));
    assert_eq!(style_of(&wb, 0, 0, 0).color, Some(0xC00000));
    assert_eq!(style_of(&wb, 0, 1, 1).fill, Some(0xFFFF00));
    assert_eq!(style_of(&wb, 0, 1, 1).color, None);
    // Cells with the same format share one style.
    assert_eq!(wb.sheets[0].style_id(0, 1), wb.sheets[0].style_id(1, 0));
    assert!(wb.modified);

    // Undo and redo, one step per change.
    wb.undo();
    assert_eq!(style_of(&wb, 0, 0, 0).color, None);
    assert_eq!(style_of(&wb, 0, 0, 0).fill, Some(0xFFFF00));
    wb.undo();
    assert_eq!(wb.sheets[0].style_id(0, 0), 0);
    assert_eq!(wb.sheets[0].style_id(1, 1), 0);
    wb.redo();
    wb.redo();
    assert_eq!(style_of(&wb, 0, 0, 0).color, Some(0xC00000));

    // "No fill" and "Automatic" take the color off again.
    wb.format(0, 0, 0, 0, 0, FormatChange::Fill(None)).unwrap();
    wb.format(0, 0, 0, 0, 0, FormatChange::Color(None)).unwrap();
    assert_eq!(wb.sheets[0].style_id(0, 0), 0);

    // Ctrl+0: fill and text color off in one step.
    wb.format(0, 0, 0, 0, 0, FormatChange::Fill(Some(0xFFFF00))).unwrap();
    wb.format(0, 0, 0, 0, 0, FormatChange::Color(Some(0x0070C0))).unwrap();
    wb.format(0, 0, 0, 0, 0, FormatChange::NoColors).unwrap();
    assert_eq!(wb.sheets[0].style_id(0, 0), 0);
    wb.undo();
    assert_eq!(style_of(&wb, 0, 0, 0).fill, Some(0xFFFF00));
    assert_eq!(style_of(&wb, 0, 0, 0).color, Some(0x0070C0));
    wb.redo();

    // An empty cell can be colored too, and the colors are saved.
    wb.format(0, 3, 2, 3, 2, FormatChange::Fill(Some(0x00B050))).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("colors.xlsx");
    speedsheet_core::io::save(&mut wb, &path, 0).unwrap();
    let back = speedsheet_core::io::open(&path).unwrap();
    assert_eq!(style_of(&back, 0, 0, 1).fill, Some(0xFFFF00));
    assert_eq!(style_of(&back, 0, 3, 2).fill, Some(0x00B050));
}

#[test]
fn coloring_keeps_the_rest_of_the_format() {
    use speedsheet_core::style::{CellStyle, FormatChange};
    let mut wb = wb_with(&[&["5"]]);
    wb.styles.push(CellStyle { bold: true, num_fmt: Some("0.00".into()), ..Default::default() });
    wb.sheets[0].set_style_id(0, 0, 1);
    wb.format(0, 0, 0, 0, 0, FormatChange::Fill(Some(0x123456))).unwrap();
    let s = style_of(&wb, 0, 0, 0);
    assert!(s.bold);
    assert_eq!(s.num_fmt.as_deref(), Some("0.00"));
    assert_eq!(s.fill, Some(0x123456));
}

#[test]
fn coloring_a_filtered_range_skips_hidden_rows() {
    use speedsheet_core::style::FormatChange;
    use speedsheet_core::{Filter, FilterCond, FilterOp};
    let mut wb = wb_with(&[&["city"], &["Gent"], &["Brugge"], &["Gent"]]);
    let f = FilterCond { col: 0, op: FilterOp::Equals { value: "Gent".into() } };
    wb.set_filter(0, Some(Filter { header: true, conds: vec![f] })).unwrap();
    // View rows 1..=2 are data rows 1 and 3.
    wb.format(0, 1, 0, 2, 0, FormatChange::Fill(Some(0xFF0000))).unwrap();
    assert_eq!(style_of(&wb, 0, 1, 0).fill, Some(0xFF0000));
    assert_eq!(style_of(&wb, 0, 2, 0).fill, None);
    assert_eq!(style_of(&wb, 0, 3, 0).fill, Some(0xFF0000));
}

#[test]
fn coloring_stops_at_the_sheet_edge() {
    use speedsheet_core::style::FormatChange;
    use speedsheet_core::{MAX_COLS, MAX_ROWS};
    let mut wb = Workbook::new();
    let last_col = MAX_COLS - 1;
    let ch = wb.format(0, MAX_ROWS - 1, last_col - 1, MAX_ROWS + 3, last_col + 5, FormatChange::Fill(Some(0xFF))).unwrap();
    assert_eq!((ch.row, ch.col), (MAX_ROWS - 1, last_col - 1));
    assert_eq!(wb.sheets[0].extent(), (MAX_ROWS, MAX_COLS));
    assert_eq!(style_of(&wb, 0, MAX_ROWS - 1, last_col).fill, Some(0xFF));
    // Nothing to change: no undo step.
    wb.undo();
    assert!(!wb.can_undo());
    wb.format(0, 0, 0, 0, 0, FormatChange::Fill(None)).unwrap();
    assert!(!wb.can_undo());
}

// ---- #23: common Excel functions recalculate instead of turning into #NAME?.

#[test]
fn common_excel_functions_recalculate() {
    let col: Vec<Vec<String>> = [
        "31/01/2026",
        "=EDATE(B1,1)",
        "=EOMONTH(B1,0)",
        "=TIME(8,30,0)",
        "=PMT(0.05/12,360,200000)",
        "=SUM(OFFSET(B1,0,0,1,1))",
        "=INDIRECT(\"B1\")",
        "=SWITCH(2,1,\"a\",2,\"b\")",
        "=NETWORKDAYS(B1,B1+30)",
        "=DATEDIF(B1,DATE(2027,1,1),\"m\")",
        "=RANK(B1,B1:B1)",
    ]
    .iter()
    .map(|s| vec![s.to_string()])
    .collect();
    let mut wb = Workbook::new();
    wb.set_inputs(0, 0, 1, &col).unwrap();
    set(&mut wb, 0, 0, 1, "28/02/2026");
    let date = |r| wb.sheets[0].value(r, 1).as_number().unwrap();
    let ymd = |r| speedsheet_core::value::serial_to_ymd(date(r));
    assert_eq!(ymd(1), (2026, 3, 28), "EDATE");
    assert_eq!(ymd(2), (2026, 2, 28), "EOMONTH");
    assert!((date(3) - 8.5 / 24.0).abs() < 1e-12, "TIME");
    assert_eq!(format!("{:.2}", date(4)), "-1073.64", "PMT");
    assert_eq!(ymd(5), (2026, 2, 28), "OFFSET");
    assert_eq!(ymd(6), (2026, 2, 28), "INDIRECT follows the change");
    assert_eq!(show(&wb, 0, 7, 1), "b", "SWITCH");
    assert_eq!(show(&wb, 0, 8, 1), "21", "NETWORKDAYS");
    assert_eq!(show(&wb, 0, 9, 1), "10", "DATEDIF");
    assert_eq!(show(&wb, 0, 10, 1), "1", "RANK");
}

#[test]
fn more_excel_functions() {
    let mut wb = wb_with(&[&["3", "x"], &["1", ""], &["4", "TRUE"], &["1", "Total"], &["5", ""]]);
    let cases = [
        ("=TEXT(EDATE(DATE(2026,1,31),1),\"yyyy-mm-dd\")", "2026-02-28"),
        ("=TEXT(EDATE(DATE(2024,3,31),-1),\"yyyy-mm-dd\")", "2024-02-29"),
        ("=TEXT(EOMONTH(DATE(2026,1,15),-2),\"yyyy-mm-dd\")", "2025-11-30"),
        ("=EDATE(-1,1)", "#NUM!"),
        ("=EDATE(1,120000)", "#NUM!"),
        ("=EDATE(DATE(2026,1,1),-1E+300)", "#NUM!"),
        ("=TIME(0,0,30)", "00:00:30"),
        ("=PMT(0,10,1000,500)", "-150"),
        ("=ROUND(PMT(0.1,2,100,50),4)", "-81.4286"),
        ("=NETWORKDAYS(DATE(2026,3,2),DATE(2026,3,2))", "1"),
        ("=NETWORKDAYS(-1,5)", "#NUM!"),
        ("=NETWORKDAYS(DATE(2026,3,2),DATE(2026,3,6),DATE(2026,3,10))", "5"),
        ("=NETWORKDAYS(DATE(2026,3,2),DATE(2026,3,8),DATE(2026,3,7))", "5"),
        ("=NETWORKDAYS(DATE(2026,1,1),DATE(2026,12,31))", "261"),
        ("=DATEDIF(5,5,\"D\")", "0"),
        ("=DATEDIF(-1,5,\"D\")", "#NUM!"),
        ("=DATEDIF(0,5,\"D\")", "5"),
        ("=DATEDIF(1,2958465,\"D\")", "2958464"),
        ("=DATEDIF(1,2958466,\"D\")", "#NUM!"),
        ("=DATEDIF(DATE(2026,1,15),DATE(2026,3,15),\"M\")", "2"),
        ("=DATEDIF(DATE(2020,5,15),DATE(2026,5,15),\"YD\")", "0"),
        ("=PERCENTILE(A1:A5,1)", "5"),
        ("=PERCENTILE(A1:A5,0)", "1"),
        ("=ADDRESS(1,1,5)", "#VALUE!"),
        ("=HYPERLINK(\"https://example.com\",)", "https://example.com"),
        ("=OFFSET(A1,0,-1)", "#REF!"),
        ("=OFFSET(A1,0,0,1,0)", "#REF!"),
        ("=OFFSET(A1,1048576,0)", "#REF!"),
        ("=OFFSET(A1,0,16384)", "#REF!"),
        ("=ROWS(OFFSET(A1,1048575,16383))", "1"),
        ("=TIME(25,0,0)", "01:00:00"),
        ("=TIME(0,-1,0)", "#NUM!"),
        ("=PMT(0,10,1000)", "-100"),
        ("=ROUND(PMT(0.1,2,100,0,1),4)", "-52.381"),
        ("=PMT(0.1,0,100)", "#NUM!"),
        ("=SWITCH(\"B\",\"a\",1,\"b\",2)", "2"),
        ("=SWITCH(9,1,\"a\",\"none\")", "none"),
        ("=SWITCH(9,1,\"a\")", "#N/A"),
        ("=SWITCH(1/0,1,\"a\")", "#DIV/0!"),
        ("=NETWORKDAYS(DATE(2026,3,30),DATE(2026,2,28))", "-21"),
        ("=NETWORKDAYS(DATE(2026,3,2),DATE(2026,3,6),DATE(2026,3,4))", "4"),
        ("=NETWORKDAYS(DATE(2026,3,7),DATE(2026,3,8))", "0"),
        ("=DATEDIF(DATE(2020,5,15),DATE(2026,3,10),\"Y\")", "5"),
        ("=DATEDIF(DATE(2020,5,15),DATE(2026,3,10),\"YM\")", "9"),
        ("=DATEDIF(DATE(2020,5,15),DATE(2026,3,10),\"MD\")", "23"),
        ("=DATEDIF(DATE(2020,5,15),DATE(2026,3,10),\"YD\")", "299"),
        ("=DATEDIF(DATE(2020,5,15),DATE(2026,3,10),\"D\")", "2125"),
        ("=DATEDIF(DATE(2026,1,2),DATE(2026,1,1),\"D\")", "#NUM!"),
        ("=DATEDIF(1,2,\"Q\")", "#NUM!"),
        ("=RANK(4,A1:A5)", "2"),
        ("=RANK(1,A1:A5,1)", "1"),
        ("=RANK.AVG(1,A1:A5,1)", "1.5"),
        ("=RANK(2,A1:A5)", "#N/A"),
        ("=PERCENTILE(A1:A5,0.5)", "3"),
        ("=PERCENTILE.INC(A1:A5,0.3)", "1.4"),
        ("=QUARTILE(A1:A5,3)", "4"),
        ("=PERCENTILE(A1:A5,2)", "#NUM!"),
        ("=N(A1)+N(B1)+N(TRUE)", "4"),
        ("=N(1/0)", "#DIV/0!"),
        ("=ADDRESS(2,3)", "$C$2"),
        ("=ADDRESS(2,3,4)", "C2"),
        ("=ADDRESS(2,28,2)", "AB$2"),
        ("=ADDRESS(2,3,3,FALSE)", "R[2]C3"),
        ("=ADDRESS(1,1,1,TRUE,\"My Data\")", "'My Data'!$A$1"),
        ("=ADDRESS(0,1)", "#VALUE!"),
        ("=HYPERLINK(\"https://example.com\",\"site\")", "site"),
        ("=HYPERLINK(\"https://example.com\")", "https://example.com"),
        ("=SUM(OFFSET(A1,1,0,3))", "6"),
        ("=OFFSET(A1,2,1)", "TRUE"),
        ("=ROWS(OFFSET(A1,0,0,4,2))*COLUMNS(OFFSET(A1,0,0,4,2))", "8"),
        ("=OFFSET(A1,-1,0)", "#REF!"),
        ("=OFFSET(A1,0,0,0)", "#REF!"),
        ("=SUM(INDIRECT(\"A1:A\"&5))", "14"),
        ("=INDIRECT(\"B\"&4)", "Total"),
        ("=INDIRECT(\"nonsense here\")", "#REF!"),
        ("=INDIRECT(\"A1\",FALSE)", "#REF!"),
    ];
    for (i, (f, _)) in cases.iter().enumerate() {
        set(&mut wb, 0, i, 4, f);
    }
    for (i, (f, want)) in cases.iter().enumerate() {
        assert_eq!(&show(&wb, 0, i, 4), want, "formula {f}");
    }
}

#[test]
fn offset_and_indirect_follow_cells_they_do_not_name() {
    // INDIRECT reads A2 without naming it, so it must recalculate whenever anything changes.
    let mut wb = wb_with(&[&["A2", "=INDIRECT(A1)", "=SUM(OFFSET(A1,1,0,2))"], &["5"], &["7"]]);
    assert_eq!(show(&wb, 0, 0, 1), "5");
    assert_eq!(show(&wb, 0, 0, 2), "12");
    set(&mut wb, 0, 1, 0, "6");
    assert_eq!(show(&wb, 0, 0, 1), "6");
    set(&mut wb, 0, 2, 0, "1");
    assert_eq!(show(&wb, 0, 0, 2), "7");
    wb.names.push(name("Start", "Sheet1!$A$3"));
    set(&mut wb, 0, 3, 0, "=INDIRECT(\"Start\")*2");
    assert_eq!(show(&wb, 0, 3, 0), "2");
}

// ---- #24: with a filter on, the name box goes to the sheet row it names.

#[test]
fn name_box_rows_are_sheet_rows_under_a_filter() {
    use speedsheet_core::{Filter, FilterCond, FilterOp};
    let mut wb = wb_with(&[&["status"], &["nieuw"], &["lid"], &["nieuw"], &["nieuw"], &["lid"], &["lid"]]);
    let f = FilterCond { col: 0, op: FilterOp::NotIn { values: vec!["nieuw".into()] } };
    wb.set_filter(0, Some(Filter { header: true, conds: vec![f] })).unwrap();
    let s = &wb.sheets[0];
    // Visible: rows 1, 3, 6 and 7 (data rows 0, 2, 5, 6).
    assert_eq!(s.view_row(5), Some(2), "A6 is the third visible row");
    assert_eq!(s.data_row(2), Some(5));
    assert_eq!(s.view_row(3), None, "A4 is hidden by the filter");
    assert_eq!(s.view_row(100), None, "rows below the data are not shown under a filter");
    wb.set_filter(0, None).unwrap();
    assert_eq!(wb.sheets[0].view_row(3), Some(3));
}

// ---- #25: paste over a merged cell must not overwrite the rows below or hide values in it.

#[test]
fn paste_over_part_of_a_merged_cell_is_refused() {
    use speedsheet_core::{io, ops, Error};
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/styled-members.xlsx");
    let mut wb = io::open(&path).unwrap();
    let s = &wb.sheets[0];
    let m = *s.merge_at(0, 8).expect("H1:J1 is merged");
    assert_eq!((m.r0, m.c0, m.r1, m.c1), (0, 7, 0, 9));
    let before: Vec<String> = (0..3).flat_map(|r| (7..10).map(move |c| (r, c))).map(|(r, c)| s.value(r, c).display()).collect();
    let undo_before = wb.can_undo();

    // Clicking I1 selects the merge, so the paste starts at H1: a 2x2 block hides X2 in I1.
    let grid = ops::parse_tsv("X1\tX2\nY1\tY2\n");
    assert!(matches!(wb.set_inputs(0, 0, 7, &grid), Err(Error::MergedCell)));
    // A cut checks first, so it never clears its cells for a paste that is then refused.
    assert!(matches!(wb.check_inputs(0, 0, 7, &grid), Err(Error::MergedCell)));
    assert!(matches!(wb.check_inputs(0, 0, 8, &[vec!["x".into()]]), Err(Error::MergedCell)));
    assert!(wb.check_inputs(0, 0, 7, &[vec!["x".into()], vec!["y".into()]]).is_ok());
    assert!(wb.check_inputs(0, 0, 10, &grid).is_ok());
    let far = u32::MAX as usize + 1; // must not wrap around to row 1
    assert!(wb.check_inputs(0, far, 8, &[vec!["x".into()]]).is_ok());
    // Covering the whole merge still puts values into its hidden cells.
    assert!(matches!(wb.set_inputs(0, 0, 7, &ops::parse_tsv("a\tb\tc")), Err(Error::MergedCell)));
    let s = &wb.sheets[0];
    let after: Vec<String> = (0..3).flat_map(|r| (7..10).map(move |c| (r, c))).map(|(r, c)| s.value(r, c).display()).collect();
    assert_eq!(after, before, "nothing changed, the headers in row 2 neither");
    assert_eq!(wb.can_undo(), undo_before, "no undo step for a refused paste");

    // One value goes into the merge's own (top-left) cell, as typing does.
    wb.set_inputs(0, 0, 7, &[vec!["New title".into()]]).unwrap();
    assert_eq!(wb.sheets[0].value(0, 7).display(), "New title");
    // A column pasted from the top-left cell down does not touch the hidden cells.
    wb.set_inputs(0, 0, 7, &ops::parse_tsv("Top\nBelow")).unwrap();
    assert_eq!(wb.sheets[0].value(1, 7).display(), "Below");
}

// ---- Issue #37: "I can't open links when a cell holds a link."

/// A file with the kinds of hyperlink Excel makes: a web page, a mail address, a place in the
/// workbook, a file on disk, a link on a number and one over a range of cells.
fn links_file(path: &std::path::Path) {
    use rust_xlsxwriter::{Url, Workbook as X};
    let mut x = X::new();
    let ws = x.add_worksheet();
    ws.write_string(0, 0, "name").unwrap();
    ws.write_url_with_text(1, 0, "https://example.com/b?x=1&y=2", "b site").unwrap();
    ws.write_url(2, 0, Url::new("mailto:a@example.com").set_tip("mail a")).unwrap();
    ws.write_url_with_text(3, 0, "internal:Data!B5", "to data").unwrap();
    ws.write_url_with_text(4, 0, r"file:///C:\Temp\other.xlsx", "other file").unwrap();
    ws.write_url(5, 0, "https://example.com/page#part").unwrap();
    ws.write_url_with_text(1, 1, "https://example.com/n", "x").unwrap();
    ws.write_number(1, 1, 3.0).unwrap(); // a number with a link on it
    for (r, v) in [(2, 1.0), (3, 4.0), (4, 2.0), (5, 5.0)] {
        ws.write_number(r, 1, v).unwrap();
    }
    let data = x.add_worksheet().set_name("Data").unwrap();
    data.write_string(4, 1, "here").unwrap();
    x.save(path).unwrap();
}

fn web(url: &str) -> Option<Follow> {
    Some(Follow::Web { url: url.into() })
}

#[test]
fn links_in_cells_can_be_followed() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("links.xlsx");
    links_file(&p);
    let wb = speedsheet_core::io::open(&p).unwrap();
    assert!(wb.losses.is_empty(), "links are kept: {:?}", wb.losses);
    assert_eq!(wb.follow_link(0, 1, 0), web("https://example.com/b?x=1&y=2"));
    assert_eq!(wb.follow_link(0, 2, 0), web("mailto:a@example.com"));
    assert_eq!(wb.follow_link(0, 3, 0), Some(Follow::Cell { sheet: 1, row: 4, col: 1 }));
    assert_eq!(wb.follow_link(0, 4, 0), Some(Follow::Other { target: r"file:///C:\Temp\other.xlsx".into() }));
    assert_eq!(wb.follow_link(0, 5, 0), web("https://example.com/page#part"));
    assert_eq!(wb.follow_link(0, 1, 1), web("https://example.com/n"));
    assert_eq!(show(&wb, 0, 1, 1), "3", "the number stays a number");
    assert_eq!(wb.follow_link(0, 0, 0), None);
    assert_eq!(wb.sheets[0].links[&(2, 0)].tooltip, "mail a");
    let block = speedsheet_core::ops::block(&wb, 0, 0, 5, 0, 1);
    assert_eq!(block.links, vec![2, 3, 4, 6, 8, 10], "the grid knows which cells are links");
}

#[test]
fn links_survive_save_and_move_with_sorted_rows() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("links.xlsx");
    links_file(&p);
    let mut wb = speedsheet_core::io::open(&p).unwrap();
    // Typing over a linked cell keeps its link, like in Excel.
    set(&mut wb, 0, 1, 0, "b");
    wb.sort(0, 1, true, true).unwrap(); // by column B: 3 (b), 1 (mail), 4 (data), 2 (file), 5 (page)
    let order: Vec<String> = (1..=5).map(|r| show(&wb, 0, r, 1)).collect();
    assert_eq!(order, ["1", "2", "3", "4", "5"]);
    assert_eq!(wb.follow_link(0, 1, 0), web("mailto:a@example.com"));
    assert_eq!(wb.follow_link(0, 2, 0), Some(Follow::Other { target: r"file:///C:\Temp\other.xlsx".into() }));
    assert_eq!(wb.follow_link(0, 3, 0), web("https://example.com/b?x=1&y=2"));
    assert_eq!(wb.follow_link(0, 3, 1), web("https://example.com/n"));
    assert_eq!(wb.follow_link(0, 4, 0), Some(Follow::Cell { sheet: 1, row: 4, col: 1 }));

    let saved = dir.path().join("saved.xlsx");
    speedsheet_core::io::save(&mut wb, &saved, 0).unwrap();
    let again = speedsheet_core::io::open(&saved).unwrap();
    assert!(again.losses.is_empty(), "{:?}", again.losses);
    assert_eq!(again.sheets[0].links, wb.sheets[0].links);
    assert_eq!(show(&again, 0, 3, 0), "b");
    assert_eq!(show(&again, 0, 3, 1), "3");

    wb.undo();
    assert_eq!(wb.follow_link(0, 1, 0), web("https://example.com/b?x=1&y=2"), "undo puts the links back");
    assert_eq!(wb.follow_link(0, 1, 1), web("https://example.com/n"));
}

#[test]
fn hyperlink_formulas_and_typed_addresses_are_links() {
    let mut wb = wb_with(&[
        &["https://example.com", "www.example.com", "see https://x.be", "example.com"],
        &[
            "=HYPERLINK(\"https://example.com/\"&D2,\"go\")",
            "=HYPERLINK(\"#Sheet2!C3\")",
            "=HYPERLINK(\"#Target\",\"named\")",
            "page",
        ],
        &["=hyperlink(A1)", "=HYPERLINK(\"C:\\x.bat\")", "=1+1", "mailto:a@b.c"],
    ]);
    wb.add_sheet(Some("Sheet2".into()));
    wb.names.push(name("Target", "Sheet2!$D$9"));
    assert_eq!(wb.follow_link(0, 0, 0), web("https://example.com"));
    assert_eq!(wb.follow_link(0, 0, 1), web("https://www.example.com"));
    assert_eq!(wb.follow_link(0, 0, 2), None, "only whole addresses");
    assert_eq!(wb.follow_link(0, 0, 3), None);
    assert_eq!(wb.follow_link(0, 1, 0), web("https://example.com/page"), "evaluated where it stands");
    assert_eq!(wb.follow_link(0, 1, 1), Some(Follow::Cell { sheet: 1, row: 2, col: 2 }));
    assert_eq!(wb.follow_link(0, 1, 2), Some(Follow::Cell { sheet: 1, row: 8, col: 3 }), "a defined name");
    assert_eq!(wb.follow_link(0, 2, 0), web("https://example.com"));
    assert_eq!(wb.follow_link(0, 2, 1), Some(Follow::Other { target: "C:\\x.bat".into() }), "files are not opened");
    assert_eq!(wb.follow_link(0, 2, 2), None);
    assert_eq!(wb.follow_link(0, 2, 3), web("mailto:a@b.c"));
    assert_eq!(wb.follow_link(0, 9, 9), None);
    assert_eq!(wb.follow_link(5, 0, 0), None, "no such sheet");
    // Places that are not on a sheet, and names that point at each other, lead nowhere.
    wb.names.push(name("Loop", "Loop"));
    for (i, place) in ["#Sheet2!XFE1", "#Sheet2!A1048577", "#Loop", "#Nowhere!A1"].iter().enumerate() {
        set(&mut wb, 0, 4, i, &format!("=HYPERLINK(\"{place}\")"));
        assert_eq!(wb.follow_link(0, 4, i), Some(Follow::Other { target: place.to_string() }), "{place}");
    }
    // An empty link location is no link.
    set(&mut wb, 0, 7, 0, "=HYPERLINK(\"  \",\"empty\")");
    assert_eq!(wb.follow_link(0, 7, 0), None);
    // Names may point at names, three deep.
    for (n, f) in [("Hop_a", "Hop_b"), ("Hop_b", "Hop_c"), ("Hop_c", "Hop_d"), ("Hop_d", "Sheet2!B7")] {
        wb.names.push(name(n, f));
    }
    set(&mut wb, 0, 6, 0, "=HYPERLINK(\"#Hop_b\")");
    assert_eq!(wb.follow_link(0, 6, 0), Some(Follow::Cell { sheet: 1, row: 6, col: 1 }));
    set(&mut wb, 0, 6, 1, "=HYPERLINK(\"#Hop_a\")");
    assert_eq!(wb.follow_link(0, 6, 1), Some(Follow::Other { target: "#Hop_a".into() }));
    set(&mut wb, 0, 5, 0, "=HYPERLINK(\"#Sheet2!XFD1048576\")");
    assert_eq!(wb.follow_link(0, 5, 0), Some(Follow::Cell { sheet: 1, row: 1_048_575, col: 16_383 }));
    let block = speedsheet_core::ops::block(&wb, 0, 0, 2, 0, 3);
    assert_eq!(block.links, vec![0, 1, 4, 5, 6, 8, 9, 11]);
}
