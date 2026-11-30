//! Write a questionnaire like the ones used for privacy assessments (DPIA): check boxes for
//! "Ja / Nee", questions with a bold word inside the text, print set to landscape A4, one page
//! wide, and a colored sheet tab.
//! `cargo run -p speedsheet-core --example gen_form -- testdata/form-checkboxes.xlsx`
//!
//! rust_xlsxwriter cannot make form controls, so the check boxes are written here as Excel writes
//! them in its VML drawing, independent of SpeedSheet's own writer.

use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook};

/// One VML check box: anchor (col, dx, row, dy, col, dx, row, dy), label, checked, linked cell.
fn checkbox(id: usize, anchor: [u32; 8], label: &str, checked: bool, link: Option<&str>) -> String {
    let a: Vec<String> = anchor.iter().map(|v| v.to_string()).collect();
    format!(
        r##"<v:shape id="_x0000_s{id}" type="#_x0000_t201" style='position:absolute;margin-left:300pt;margin-top:20pt;width:40pt;height:14pt;z-index:{id};mso-wrap-style:tight' filled="f" fillcolor="window [65]" stroked="f" strokecolor="windowText [64]" o:insetmode="auto">
  <v:path shadowok="t" strokeok="t" fillok="t"/>
  <o:lock v:ext="edit" rotation="t"/>
  <v:textbox style='mso-direction-alt:auto' o:singleclick="f">
   <div style='text-align:left'><font face="Tahoma" size="160" color="#000000">{label}</font></div>
  </v:textbox>
  <x:ClientData ObjectType="Checkbox">
   <x:SizeWithCells/>
   <x:Anchor>
    {anchor}</x:Anchor>
   <x:AutoFill>False</x:AutoFill>
   <x:AutoLine>False</x:AutoLine>
   <x:TextVAlign>Center</x:TextVAlign>
   <x:NoThreeD/>{checked}{link}
  </x:ClientData>
 </v:shape>"##,
        anchor = a.join(", "),
        checked = if checked { "\n  <x:Checked>1</x:Checked>" } else { "" },
        link = link.map(|l| format!("\n  <x:FmlaLink>{l}</x:FmlaLink>")).unwrap_or_default(),
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).unwrap_or_else(|| "testdata/form-checkboxes.xlsx".into());
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.set_name("Vragenlijst")?;
    let head = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0x95B3D7))
        .set_border(FormatBorder::Thin)
        .set_border_color(Color::RGB(0x95B3D7));
    let text = Format::new()
        .set_text_wrap()
        .set_align(FormatAlign::Top)
        .set_border(FormatBorder::Thin)
        .set_border_color(Color::RGB(0x95B3D7));
    let bold = Format::new().set_bold();
    let italic_grey = Format::new().set_italic().set_font_color(Color::RGB(0x7F7F7F));
    let plain = Format::new();
    for (c, h) in ["nr.", "Vraag", "Ja/Nee", "Antwoord"].iter().enumerate() {
        ws.write_string_with_format(0, c as u16, *h, &head)?;
    }
    ws.set_column_width_pixels(0, 50)?;
    ws.set_column_width_pixels(1, 330)?;
    ws.set_column_width_pixels(2, 70)?;
    ws.set_column_width_pixels(3, 330)?;
    let questions: [(&str, &str); 4] = [
        ("Doel: ", "waarom worden de gegevens verwerkt? Beschrijf het doel zo concreet mogelijk."),
        ("Gegevens: ", "welke gegevens zijn nodig om dit doel te bereiken?"),
        ("Bewaren: ", "hoe lang worden de gegevens bewaard, en waarom zo lang?"),
        ("Rechten: ", "kunnen betrokkenen hun gegevens inkijken en laten verbeteren?"),
    ];
    for (i, (lead, rest)) in questions.iter().enumerate() {
        let r = i as u32 + 1;
        ws.set_row_height_pixels(r, 60)?;
        ws.write_string_with_format(r, 0, format!("{}.", i + 1), &text)?;
        ws.write_rich_string_with_format(r, 1, &[(&bold, *lead), (&plain, *rest)], &text)?;
        ws.write_blank(r, 2, &text)?;
        ws.write_rich_string_with_format(r, 3, &[(&italic_grey, "Beschrijf hier.")], &text)?;
    }
    ws.write_string(0, 5, "Gekoppeld")?;
    ws.write_boolean(1, 5, true)?;
    ws.set_freeze_panes(1, 0)?;
    ws.set_landscape().set_paper_size(9).set_print_fit_to_pages(1, 0).set_print_center_horizontally(true);
    ws.set_margins(0.25, 0.25, 0.75, 0.75, 0.3, 0.3);
    ws.set_tab_color(Color::RGB(0xED7D31));
    let ws = wb.add_worksheet();
    ws.set_name("Uitleg")?;
    ws.write(0, 0, "Vink per vraag Ja of Nee aan in kolom C.")?;

    // Two boxes per question in column C: "Ja" near the top of the row, "Nee" below it. The box
    // of question 1 "Ja" is checked; question 3 "Ja" follows cell F2 (TRUE).
    let mut shapes = String::new();
    let mut id = 1025;
    for q in 0..4u32 {
        let row = q + 1;
        let (ja_checked, ja_link) = match q {
            0 => (true, None),
            2 => (false, Some("$F$2")),
            _ => (false, None),
        };
        shapes.push_str(&checkbox(id, [2, 6, row, 6, 2, 60, row, 26], "Ja", ja_checked, ja_link));
        shapes.push_str(&checkbox(id + 1, [2, 6, row, 30, 2, 60, row, 50], "Nee", false, None));
        id += 2;
    }
    let vml = format!(
        r##"<xml xmlns:v="urn:schemas-microsoft-com:vml"
 xmlns:o="urn:schemas-microsoft-com:office:office"
 xmlns:x="urn:schemas-microsoft-com:office:excel">
 <o:shapelayout v:ext="edit">
  <o:idmap v:ext="edit" data="1"/>
 </o:shapelayout><v:shapetype id="_x0000_t201" coordsize="21600,21600" o:spt="201"
  path="m,l,21600r21600,l21600,xe">
  <v:stroke joinstyle="miter"/>
  <v:path shadowok="f" o:extrusionok="f" strokeok="f" fillok="f" o:connecttype="rect"/>
  <o:lock v:ext="edit" shapetype="t"/>
 </v:shapetype>{shapes}</xml>"##
    );
    let package = wb.save_to_buffer()?;
    let out = speedsheet_core::controls::add_vml_drawings(&package, &[(1, vml)])?;
    std::fs::write(&path, out)?;
    println!("wrote {path}");
    Ok(())
}
