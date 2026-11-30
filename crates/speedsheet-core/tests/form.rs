//! Questionnaires (like a DPIA): form-control check boxes, rich text in cells, print settings and
//! tab colors. Read from `testdata/form-checkboxes.xlsx` (made by `examples/gen_form.rs`, which
//! writes the check boxes as Excel does), changed, saved and read back.

use std::path::{Path, PathBuf};

use speedsheet_core::{io, ops, Cell, Value, Workbook};

fn form() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/form-checkboxes.xlsx")
}

fn states(wb: &Workbook, sheet: usize) -> Vec<u8> {
    (0..wb.sheets[sheet].checkboxes.len()).map(|i| wb.checkbox_state(sheet, i)).collect()
}

fn reopen(wb: &mut Workbook) -> Workbook {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("saved.xlsx");
    io::save(wb, &out, 0).unwrap();
    io::open(&out).unwrap()
}

#[test]
fn reads_checkboxes_rich_text_and_print_settings_without_losses() {
    let wb = io::open(&form()).unwrap();
    assert!(wb.losses.is_empty(), "{:?}", wb.losses);
    let sh = &wb.sheets[0];
    let labels: Vec<&str> = sh.checkboxes.iter().map(|b| b.label.as_str()).collect();
    assert_eq!(labels, ["Ja", "Nee", "Ja", "Nee", "Ja", "Nee", "Ja", "Nee"]);
    // Question 1 "Ja" is checked in the file; question 3 "Ja" follows F2, which is TRUE.
    assert_eq!(states(&wb, 0), [1, 0, 0, 0, 1, 0, 0, 0]);
    let b = &sh.checkboxes[0];
    assert_eq!((b.from.row, b.from.col, b.from.dx, b.from.dy), (1, 2, 6.0, 6.0));
    assert_eq!((b.to.row, b.to.col, b.to.dx, b.to.dy), (1, 2, 60.0, 26.0));

    let Cell::Rich(rt) = sh.cell(1, 1) else { panic!("B2 should be rich text: {:?}", sh.cell(1, 1)) };
    assert_eq!(rt.text(), "Doel: waarom worden de gegevens verwerkt? Beschrijf het doel zo concreet mogelijk.");
    assert_eq!(rt.runs[0].text, "Doel: ");
    assert!(rt.runs[0].font.as_ref().is_some_and(|f| f.bold));
    assert!(
        matches!(sh.cell(1, 3), Cell::Rich(r) if r.runs[0].font.as_ref().is_some_and(|f| f.italic && f.color == Some(0x7F7F7F)))
    );
    // Formulas, search and the grid see the plain text.
    assert_eq!(
        sh.cell(1, 1).value(),
        &Value::text("Doel: waarom worden de gegevens verwerkt? Beschrijf het doel zo concreet mogelijk.")
    );
    let block = ops::block(&wb, 0, 0, 4, 0, 3);
    assert_eq!(block.text[5], "Doel: waarom worden de gegevens verwerkt? Beschrijf het doel zo concreet mogelijk.");
    assert_eq!(block.rich.iter().map(|(k, _)| *k).collect::<Vec<_>>(), [5, 7, 9, 11, 13, 15, 17, 19]);

    assert!(sh.page.landscape);
    assert_eq!((sh.page.paper, sh.page.fit, sh.page.center_h), (Some(9), Some((1, 0)), true));
    assert_eq!(sh.page.margins, Some([0.25, 0.25, 0.75, 0.75, 0.3, 0.3]));
    assert_eq!(sh.tab_color, Some(0xED7D31));
    assert_eq!(sh.row_height(1), Some(60.0));
}

#[test]
fn clicking_a_checkbox_toggles_it_and_undo_puts_it_back() {
    let mut wb = io::open(&form()).unwrap();
    wb.toggle_checkbox(0, 1).unwrap();
    assert_eq!(states(&wb, 0), [1, 1, 0, 0, 1, 0, 0, 0]);
    assert!(wb.modified);
    wb.toggle_checkbox(0, 0).unwrap();
    assert_eq!(states(&wb, 0)[..2], [0, 1]);
    wb.undo();
    wb.undo();
    assert_eq!(states(&wb, 0)[..2], [1, 0]);
    wb.redo();
    assert_eq!(states(&wb, 0)[..2], [1, 1]);
    assert!(wb.toggle_checkbox(0, 99).is_err());
}

#[test]
fn a_linked_checkbox_writes_its_cell_and_follows_it() {
    let mut wb = io::open(&form()).unwrap();
    wb.toggle_checkbox(0, 4).unwrap();
    assert_eq!(wb.sheets[0].cell(1, 5).value(), &Value::Bool(false));
    assert_eq!(wb.checkbox_state(0, 4), 0);
    wb.undo();
    assert_eq!(wb.sheets[0].cell(1, 5).value(), &Value::Bool(true));
    assert_eq!(wb.checkbox_state(0, 4), 1);
    // Typing in the cell moves the box too.
    wb.set_inputs(0, 1, 5, &[vec!["FALSE".to_string()]]).unwrap();
    assert_eq!(wb.checkbox_state(0, 4), 0);
    wb.set_inputs(0, 1, 5, &[vec!["#N/A".to_string()]]).unwrap();
    assert_eq!(wb.checkbox_state(0, 4), 2);
}

#[test]
fn save_keeps_checkboxes_rich_text_and_print_settings() {
    let mut wb = io::open(&form()).unwrap();
    wb.toggle_checkbox(0, 3).unwrap();
    let before = states(&wb, 0);
    let mut back = reopen(&mut wb);
    assert!(back.losses.is_empty(), "{:?}", back.losses);
    assert_eq!(states(&back, 0), before);
    for (a, b) in wb.sheets[0].checkboxes.iter().zip(&back.sheets[0].checkboxes) {
        assert_eq!((a.from, a.to, &a.label, &a.link), (b.from, b.to, &b.label, &b.link));
    }
    for (a, b) in wb.sheets.iter().zip(&back.sheets) {
        assert_eq!(a.rows, b.rows, "{}", a.name);
        assert_eq!((&a.page, a.tab_color), (&b.page, b.tab_color), "{}", a.name);
    }
    // Saved again: still the same (the second sheet has no drawing, the first one drawing).
    let again = reopen(&mut back);
    assert_eq!(states(&again, 0), before);
    assert!(again.sheets[1].checkboxes.is_empty());
}

#[test]
fn typing_the_same_text_keeps_the_formatting_other_text_drops_it() {
    let mut wb = io::open(&form()).unwrap();
    let text = wb.sheets[0].cell(1, 1).input_text();
    wb.set_inputs(0, 1, 1, &[vec![text]]).unwrap();
    assert!(matches!(wb.sheets[0].cell(1, 1), Cell::Rich(_)));
    wb.set_inputs(0, 1, 1, &[vec!["Nieuw".to_string()]]).unwrap();
    assert_eq!(wb.sheets[0].cell(1, 1), &Cell::Value(Value::text("Nieuw")));
    wb.undo();
    assert!(matches!(wb.sheets[0].cell(1, 1), Cell::Rich(_)));
    // A formula sees the text.
    wb.set_inputs(0, 6, 0, &[vec!["=LEN(B2)".to_string()]]).unwrap();
    assert_eq!(wb.sheets[0].cell(6, 0).value(), &Value::Number(82.0));
}

#[test]
fn save_keeps_document_properties_and_sensitivity_labels() {
    use speedsheet_core::docprops::{DocProps, PropValue};
    let mut wb = io::open(&form()).unwrap();
    wb.props = DocProps {
        title: Some("DPIA".into()),
        author: Some("An".into()),
        company: Some("Stad & co".into()),
        keywords: Some("privacy".into()),
        custom: vec![
            ("MSIP_Label_1234_Name".into(), PropValue::Text("Vertrouwelijk".into())),
            ("MSIP_Label_1234_Enabled".into(), PropValue::Text("true".into())),
            ("Versie".into(), PropValue::Int(3)),
            ("Score".into(), PropValue::Number(2.5)),
            ("Nagekeken".into(), PropValue::Bool(true)),
            ("Datum".into(), PropValue::Date("2025-12-16T10:50:29Z".into())),
        ],
        ..DocProps::default()
    };
    let back = reopen(&mut wb);
    assert_eq!(back.props, wb.props);
    assert!(back.losses.is_empty(), "{:?}", back.losses);
}

/// A package with extra parts added (or replaced).
fn with_parts(package: &[u8], parts: &[(&str, &str)]) -> Vec<u8> {
    use std::io::{Read, Write};
    let mut zin = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for i in 0..zin.len() {
        let mut f = zin.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        if parts.iter().any(|(n, _)| *n == name) {
            continue;
        }
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).unwrap();
        z.start_file(name.as_str(), opts).unwrap();
        z.write_all(&bytes).unwrap();
    }
    for (name, text) in parts {
        z.start_file(*name, opts).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn open_bytes(bytes: &[u8]) -> Workbook {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("t.xlsx");
    std::fs::write(&p, bytes).unwrap();
    io::open(&p).unwrap()
}

fn lost(wb: &Workbook, what: &str) -> bool {
    wb.losses.iter().any(|l| l == what)
}

fn shape(kind: &str) -> String {
    format!(
        r#"<v:shape><v:textbox>{kind}</v:textbox><x:ClientData ObjectType="{kind}"><x:Anchor>1, 0, 1, 0, 2, 0, 2, 0</x:Anchor></x:ClientData></v:shape>"#
    )
}

#[test]
fn controls_other_than_check_boxes_are_reported() {
    let mut book = rust_xlsxwriter::Workbook::new();
    book.add_worksheet();
    let plain = book.save_to_buffer().unwrap();
    let vml = |shapes: &[&str]| format!("<xml>{}</xml>", shapes.iter().map(|k| shape(k)).collect::<String>());
    let ctrl = |n: usize| (1..=n).map(|i| (format!("xl/ctrlProps/ctrlProp{i}.xml"), "<formControlPr/>")).collect::<Vec<_>>();
    let open = |shapes: &[&str], ctrl_props: usize| {
        let package = speedsheet_core::controls::add_vml_drawings(&plain, &[(1, vml(shapes))]).unwrap();
        let parts = ctrl(ctrl_props);
        let parts: Vec<(&str, &str)> = parts.iter().map(|(n, t)| (n.as_str(), *t)).collect();
        let wb = open_bytes(&with_parts(&package, &parts));
        (wb.sheets[0].checkboxes.len(), lost(&wb, "Form and ActiveX controls"))
    };
    // Each check box has its twin in ctrlProps.
    assert_eq!(open(&["Checkbox"], 1), (1, false));
    assert_eq!(open(&["Checkbox", "Checkbox"], 2), (2, false));
    assert_eq!(open(&["Checkbox"], 0), (1, false));
    // A button is not kept; nor is a control whose drawing was not read.
    assert_eq!(open(&["Checkbox", "Button"], 2), (1, true));
    assert_eq!(open(&["Button"], 0), (0, true));
    assert_eq!(open(&["Checkbox"], 2), (1, true));
}

#[test]
fn charts_and_images_are_not_also_reported_as_shapes() {
    let mut book = rust_xlsxwriter::Workbook::new();
    let ws = book.add_worksheet();
    ws.write(0, 0, 1).unwrap();
    let mut chart = rust_xlsxwriter::Chart::new_column();
    chart.add_series().set_values("Sheet1!$A$1:$A$1");
    ws.insert_chart(2, 2, &chart).unwrap();
    let wb = open_bytes(&book.save_to_buffer().unwrap());
    assert!(lost(&wb, "Charts") && !lost(&wb, "Shapes and text boxes"), "{:?}", wb.losses);

    // A 1x1 PNG.
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01,
        0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41,
        0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let mut book = rust_xlsxwriter::Workbook::new();
    let ws = book.add_worksheet();
    ws.insert_image(1, 1, &rust_xlsxwriter::Image::new_from_buffer(PNG).unwrap()).unwrap();
    let wb = open_bytes(&book.save_to_buffer().unwrap());
    assert!(lost(&wb, "Images") && !lost(&wb, "Shapes and text boxes"), "{:?}", wb.losses);

    // A text box is.
    let mut book = rust_xlsxwriter::Workbook::new();
    let ws = book.add_worksheet();
    ws.insert_shape(1, 1, &rust_xlsxwriter::Shape::textbox().set_text("Hi")).unwrap();
    let wb = open_bytes(&book.save_to_buffer().unwrap());
    assert!(lost(&wb, "Shapes and text boxes"), "{:?}", wb.losses);
}

#[test]
fn many_check_boxes_get_shape_ids_of_their_own() {
    use speedsheet_core::controls::{Anchor, Checkbox};
    let mut wb = io::open(&form()).unwrap();
    let b = |i: u32| Checkbox {
        from: Anchor { row: i, col: 0, dx: 0.0, dy: 0.0 },
        to: Anchor { row: i, col: 1, dx: 0.0, dy: 0.0 },
        label: format!("{i}"),
        ..Checkbox::default()
    };
    wb.sheets[0].checkboxes = (0..1024).map(b).collect();
    wb.sheets[1].checkboxes = vec![b(0)];
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("many.xlsx");
    io::save(&mut wb, &out, 0).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
    let mut vml = |n: usize| {
        use std::io::Read;
        let mut s = String::new();
        zip.by_name(&format!("xl/drawings/vmlDrawing{n}.vml")).unwrap().read_to_string(&mut s).unwrap();
        s
    };
    // 1024 shapes from id 1025 need two blocks of 1024 ids; the next sheet starts after them.
    let first = vml(1);
    assert!(first.contains(r#"data="1,2""#) && first.contains("_x0000_s1025\"") && first.contains("_x0000_s2048\""));
    let second = vml(2);
    assert!(second.contains(r#"data="3""#) && second.contains("_x0000_s3073\""), "{}", &second[..300]);
    let back = io::open(&out).unwrap();
    assert_eq!((back.sheets[0].checkboxes.len(), back.sheets[1].checkboxes.len()), (1024, 1));
}

#[test]
fn rich_text_runs_without_a_font_take_the_cells_font_after_saving() {
    use speedsheet_core::rich::{RichText, RunFont, TextRun};
    use speedsheet_core::style::FormatChange;
    let mut wb = io::open(&form()).unwrap();
    wb.format(1, 0, 0, 0, 0, FormatChange::Color(Some(0x00B050))).unwrap();
    let run = |t: &str, font: Option<RunFont>| TextRun { text: t.into(), font };
    let rt = RichText::new(vec![
        run("a", None),
        run("b", Some(RunFont { bold: true, ..RunFont::default() })),
        run("", None),
        run("c", None),
    ])
    .unwrap();
    wb.sheets[1].set(0, 0, Cell::Rich(std::sync::Arc::new(rt)));
    let back = reopen(&mut wb);
    let Cell::Rich(rt) = back.sheets[1].cell(0, 0) else { panic!("{:?}", back.sheets[1].cell(0, 0)) };
    assert_eq!(rt.text(), "abc");
    // The first run has no font of its own; the last one is written with the cell's color.
    assert_eq!(rt.runs[0].font, None);
    assert_eq!(rt.runs[2].font.as_ref().and_then(|f| f.color), Some(0x00B050));
}

#[test]
fn a_checkbox_follows_a_number_in_its_cell_and_recalculates_formulas() {
    let mut wb = io::open(&form()).unwrap();
    wb.set_inputs(0, 1, 5, &[vec!["3".to_string()]]).unwrap();
    assert_eq!(wb.checkbox_state(0, 4), 1);
    wb.set_inputs(0, 1, 5, &[vec!["0".to_string()]]).unwrap();
    assert_eq!(wb.checkbox_state(0, 4), 0);
    wb.set_inputs(0, 1, 6, &[vec!["=IF(F2,\"ja\",\"nee\")".to_string()]]).unwrap();
    let change = wb.toggle_checkbox(0, 4).unwrap();
    assert_eq!(change.recalculated, 1);
    assert_eq!(wb.sheets[0].cell(1, 6).value(), &Value::text("ja"));
}

#[test]
fn rich_text_that_does_not_match_the_cell_is_reported_not_shown() {
    let mut book = rust_xlsxwriter::Workbook::new();
    let ws = book.add_worksheet();
    let bold = rust_xlsxwriter::Format::new().set_bold();
    let plain = rust_xlsxwriter::Format::new();
    ws.write_rich_string(0, 0, &[(&bold, "a"), (&plain, "_x0041_b")]).unwrap();
    // Written as `_x005F_x0041_`, which calamine decodes and the rich text reader does not: the
    // text stays as calamine read it, and the formatting is reported as not kept.
    let wb = open_bytes(&book.save_to_buffer().unwrap());
    assert_eq!(wb.sheets[0].cell(0, 0), &Cell::Value(Value::text("a_x0041_b")));
    assert!(lost(&wb, "Text formatting within cells (rich text)"), "{:?}", wb.losses);
}
