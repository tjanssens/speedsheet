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
