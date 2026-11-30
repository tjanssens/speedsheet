//! Form-control check boxes (Developer > Insert > Check Box): small boxes with a label that float
//! over the cells, like the "Ja / Nee" boxes of a questionnaire.
//!
//! Excel keeps each check box in the sheet's legacy VML drawing (since Excel 2007), and since
//! Excel 2010 also in `xl/ctrlProps/` with a DrawingML twin. SpeedSheet reads the VML and writes
//! the VML back: that is the complete description, which every Excel version reads.

use std::collections::HashSet;
use std::io::{Cursor, Read, Write};

use quick_xml::events::Event;
use serde::Serialize;

use crate::layout::{attr, push_entity, xml};
use crate::{Error, Result};

/// A corner of a control: a cell plus an offset into it, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Default)]
pub struct Anchor {
    pub row: u32,
    pub col: u32,
    pub dx: f32,
    pub dy: f32,
}

/// A form-control check box.
#[derive(Clone, Debug, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Checkbox {
    pub from: Anchor,
    pub to: Anchor,
    pub label: String,
    /// 0 = unchecked, 1 = checked, 2 = mixed. A linked cell decides instead, when there is one
    /// (see `Workbook::checkbox_state`).
    pub checked: u8,
    /// The linked cell (`$D$3`, `'Other sheet'!$D$3`): it holds TRUE or FALSE.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// What a sheet's VML drawing holds.
#[derive(Debug, Default)]
pub(crate) struct VmlControls {
    pub checkboxes: Vec<Checkbox>,
    /// Form controls other than check boxes (buttons, lists, option buttons...).
    pub others: usize,
}

/// Parse a VML anchor: "LeftColumn, LeftOffset, TopRow, TopOffset, RightColumn, RightOffset,
/// BottomRow, BottomOffset" (offsets in pixels).
fn parse_anchor(s: &str) -> Option<(Anchor, Anchor)> {
    let v: Vec<f32> = s.split(',').map(|p| p.trim().parse::<f32>()).collect::<std::result::Result<_, _>>().ok()?;
    if v.len() != 8 || v.iter().any(|x| !x.is_finite()) {
        return None;
    }
    // Offsets may be negative (LibreOffice writes "2, -2": just above the next row).
    let cell = |x: f32, max: usize| (x >= 0.0 && x <= (max - 1) as f32).then_some(x as u32);
    let from = Anchor { col: cell(v[0], crate::MAX_COLS)?, dx: v[1], row: cell(v[2], crate::MAX_ROWS)?, dy: v[3] };
    let to = Anchor { col: cell(v[4], crate::MAX_COLS)?, dx: v[5], row: cell(v[6], crate::MAX_ROWS)?, dy: v[7] };
    Some((from, to))
}

/// Read the controls of a VML drawing. Notes (comments) live in the same drawing; they are not
/// controls.
pub(crate) fn read_vml(vml: &str) -> VmlControls {
    let mut out = VmlControls::default();
    let mut x = xml(vml.as_bytes());
    let mut buf = Vec::new();
    // The shape being read: object type, label, anchor, checked, link.
    let mut kind: Option<String> = None;
    let mut label = String::new();
    let mut in_textbox = false;
    let mut field: Option<&'static str> = None;
    let mut text = String::new();
    let mut anchor: Option<(Anchor, Anchor)> = None;
    let mut checked = 0u8;
    let mut link: Option<String> = None;
    loop {
        let ev = match x.read_event_into(&mut buf) {
            Ok(Event::Eof) | Err(_) => break,
            Ok(ev) => ev,
        };
        match ev {
            Event::Start(e) => match e.local_name().as_ref() {
                "shape" => {
                    kind = None;
                    label.clear();
                    anchor = None;
                    checked = 0;
                    link = None;
                }
                "textbox" => in_textbox = true,
                "br" => {
                    if in_textbox {
                        label.push('\n');
                    }
                }
                "ClientData" => kind = attr(&e, "ObjectType").map(|v| v.into_owned()),
                "Anchor" => field = Some("anchor"),
                "Checked" => field = Some("checked"),
                "FmlaLink" => field = Some("link"),
                _ => {}
            },
            Event::Empty(e) => {
                if in_textbox && e.local_name().as_ref() == "br" {
                    label.push('\n');
                }
            }
            Event::Text(t) => {
                if field.is_some() {
                    text.push_str(&t);
                } else if in_textbox {
                    label.push_str(&t);
                }
            }
            Event::GeneralRef(g) => {
                if field.is_some() {
                    push_entity(&mut text, &g);
                } else if in_textbox {
                    push_entity(&mut label, &g);
                }
            }
            Event::End(e) => match e.local_name().as_ref() {
                "textbox" => in_textbox = false,
                "Anchor" | "Checked" | "FmlaLink" => {
                    let v = std::mem::take(&mut text);
                    match field.take() {
                        Some("anchor") => anchor = parse_anchor(&v),
                        Some("checked") => checked = v.trim().parse::<u8>().unwrap_or(0).min(2),
                        Some("link") => link = Some(v.trim().to_string()).filter(|l| !l.is_empty()),
                        _ => {}
                    }
                }
                "shape" => {
                    match kind.as_deref() {
                        Some("Note") | None => {}
                        Some("Checkbox") => match anchor.take() {
                            Some((from, to)) => out.checkboxes.push(Checkbox {
                                from,
                                to,
                                label: label.trim().to_string(),
                                checked,
                                link: link.take(),
                            }),
                            None => out.others += 1,
                        },
                        Some(_) => out.others += 1,
                    }
                    kind = None;
                }
                _ => {}
            },
            _ => {}
        }
        buf.clear();
    }
    out
}

/// Does a DrawingML part hold anything besides the twins of legacy controls (shapes marked with
/// `a14:compatExt`, which mirror the VML)? Text boxes, shapes, pictures and charts count.
pub(crate) fn drawing_has_shapes(xml_text: &str) -> bool {
    let mut x = xml(xml_text.as_bytes());
    let mut buf = Vec::new();
    // Depth inside an <sp> and whether it is a control twin.
    let mut sp_depth = 0usize;
    let mut twin = false;
    let mut fallback = 0usize;
    loop {
        let ev = match x.read_event_into(&mut buf) {
            Ok(Event::Eof) | Err(_) => return false,
            Ok(ev) => ev,
        };
        match ev {
            Event::Start(e) => {
                let n = e.local_name();
                match n.as_ref() {
                    "Fallback" => fallback += 1,
                    _ if fallback > 0 => {}
                    "sp" if sp_depth == 0 => {
                        sp_depth = 1;
                        twin = false;
                    }
                    "pic" | "graphicFrame" | "cxnSp" => return true,
                    _ if sp_depth > 0 => sp_depth += 1,
                    _ => {}
                }
            }
            Event::Empty(e) => match e.local_name().as_ref() {
                _ if fallback > 0 => {}
                // Only read at the end of an <sp>, and reset at its start.
                "compatExt" => twin = true,
                "pic" | "graphicFrame" | "cxnSp" | "sp" => return true,
                _ => {}
            },
            Event::End(e) => match e.local_name().as_ref() {
                "Fallback" => fallback = fallback.saturating_sub(1),
                _ if fallback > 0 => {}
                _ if sp_depth > 0 => {
                    sp_depth -= 1;
                    if sp_depth == 0 && !twin {
                        return true;
                    }
                }
                _ => {}
            },
            _ => {}
        }
        buf.clear();
    }
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("<br/>"),
            c => out.push(c),
        }
    }
    out
}

/// The VML drawing of one sheet's check boxes. `first_id` is the first shape id (a multiple of
/// 1024 plus one, see `o:idmap`); `blocks` the idmap blocks the shapes use. `x_px`/`y_px` give the
/// pixel position of a column/row, for the shape's absolute position (Excel goes by the anchor).
pub(crate) fn write_vml(
    boxes: &[(Checkbox, u8)],
    blocks: &[usize],
    first_id: usize,
    x_px: &dyn Fn(u32) -> f32,
    y_px: &dyn Fn(u32) -> f32,
) -> String {
    let idmap: Vec<String> = blocks.iter().map(|b| b.to_string()).collect();
    let mut s = String::with_capacity(512 + boxes.len() * 900);
    s.push_str(
        "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" \
         xmlns:x=\"urn:schemas-microsoft-com:office:excel\">\n",
    );
    s.push_str(&format!(
        " <o:shapelayout v:ext=\"edit\">\n  <o:idmap v:ext=\"edit\" data=\"{}\"/>\n </o:shapelayout>",
        idmap.join(",")
    ));
    s.push_str(
        "<v:shapetype id=\"_x0000_t201\" coordsize=\"21600,21600\" o:spt=\"201\" path=\"m,l,21600r21600,l21600,xe\">\n  \
         <v:stroke joinstyle=\"miter\"/>\n  \
         <v:path shadowok=\"f\" o:extrusionok=\"f\" strokeok=\"f\" fillok=\"f\" o:connecttype=\"rect\"/>\n  \
         <o:lock v:ext=\"edit\" shapetype=\"t\"/>\n </v:shapetype>",
    );
    for (i, (b, state)) in boxes.iter().enumerate() {
        let left = (x_px(b.from.col) + b.from.dx) * 0.75;
        let top = (y_px(b.from.row) + b.from.dy) * 0.75;
        let width = ((x_px(b.to.col) + b.to.dx) * 0.75 - left).max(1.0);
        let height = ((y_px(b.to.row) + b.to.dy) * 0.75 - top).max(1.0);
        s.push_str(&format!(
            "<v:shape id=\"_x0000_s{id}\" type=\"#_x0000_t201\" style=\"position:absolute;margin-left:{left:.1}pt;margin-top:{top:.1}pt;\
             width:{width:.1}pt;height:{height:.1}pt;z-index:{z};mso-wrap-style:tight\" filled=\"f\" fillcolor=\"window [65]\" \
             stroked=\"f\" strokecolor=\"windowText [64]\" o:insetmode=\"auto\">\n  \
             <v:path shadowok=\"t\" strokeok=\"t\" fillok=\"t\"/>\n  <o:lock v:ext=\"edit\" rotation=\"t\"/>\n  \
             <v:textbox style=\"mso-direction-alt:auto\" o:singleclick=\"f\">\n   \
             <div style=\"text-align:left\"><font face=\"Tahoma\" size=\"160\" color=\"auto\">{label}</font></div>\n  </v:textbox>\n  \
             <x:ClientData ObjectType=\"Checkbox\">\n   <x:SizeWithCells/>\n   \
             <x:Anchor>{c0}, {dx0}, {r0}, {dy0}, {c1}, {dx1}, {r1}, {dy1}</x:Anchor>\n   \
             <x:AutoFill>False</x:AutoFill>\n   <x:AutoLine>False</x:AutoLine>\n   <x:TextVAlign>Center</x:TextVAlign>\n{checked}{link}   \
             <x:NoThreeD/>\n  </x:ClientData>\n </v:shape>",
            id = first_id + i,
            z = i + 1,
            label = escape(&b.label),
            c0 = b.from.col,
            dx0 = b.from.dx.round() as i64,
            r0 = b.from.row,
            dy0 = b.from.dy.round() as i64,
            c1 = b.to.col,
            dx1 = b.to.dx.round() as i64,
            r1 = b.to.row,
            dy1 = b.to.dy.round() as i64,
            checked = if *state > 0 { format!("   <x:Checked>{state}</x:Checked>\n") } else { String::new() },
            link = b.link.as_ref().map(|l| format!("   <x:FmlaLink>{}</x:FmlaLink>\n", escape(l))).unwrap_or_default(),
        ));
    }
    s.push_str("</xml>\n");
    s
}

const VML_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing";
const VML_TYPE: &str = "application/vnd.openxmlformats-officedocument.vmlDrawing";

/// Put the `<legacyDrawing>` reference in a worksheet's XML, at its place in the schema order.
fn insert_legacy_drawing(sheet: &str, rid: &str) -> Option<String> {
    let start = sheet.find("<pageMargins").or_else(|| sheet.find("</sheetData>")).or_else(|| sheet.find("<sheetData/>"))?;
    let rest = sheet.get(start..)?;
    let before = [
        "<legacyDrawingHF",
        "<picture",
        "<oleObjects",
        "<controls",
        "<webPublishItems",
        "<tableParts",
        "<extLst",
        "</worksheet>",
    ]
    .iter()
    .filter_map(|t| rest.find(t))
    .min()?;
    let at = start + before;
    let mut out = String::with_capacity(sheet.len() + 64);
    out.push_str(sheet.get(..at)?);
    out.push_str(&format!("<legacyDrawing r:id=\"{rid}\"/>"));
    out.push_str(sheet.get(at..)?);
    if !out.contains("xmlns:r=") {
        out = out.replacen(
            "<worksheet ",
            "<worksheet xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" ",
            1,
        );
    }
    Some(out)
}

/// The number a text starts with.
fn number_at(s: &str) -> Option<usize> {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    s.get(..end)?.parse().ok()
}

/// Add a relationship to a .rels part (or make the part), returning it and the new id.
fn add_relationship(rels: Option<&str>, target: &str) -> (String, String) {
    let base = rels.unwrap_or(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"></Relationships>",
    );
    // One past the highest "rIdN" in use.
    let n = base.match_indices("Id=\"rId").filter_map(|(at, m)| number_at(base.get(at + m.len()..)?)).max().unwrap_or(0) + 1;
    let id = format!("rId{n}");
    let rel = format!("<Relationship Id=\"{id}\" Type=\"{VML_REL}\" Target=\"{target}\"/>");
    let out = match base.rfind("</Relationships>") {
        Some(at) => format!("{}{rel}{}", base.get(..at).unwrap_or(""), base.get(at..).unwrap_or("")),
        None => base.replacen("/>", &format!(">{rel}</Relationships>"), 1),
    };
    (out, id)
}

/// Add VML drawings to a written xlsx package: `(worksheet number from 1, VML)` per sheet.
/// The worksheets must not have a legacy drawing yet.
pub fn add_vml_drawings(package: &[u8], drawings: &[(usize, String)]) -> Result<Vec<u8>> {
    let werr = |e: zip::result::ZipError| Error::Write(e.to_string());
    let mut zin = zip::ZipArchive::new(Cursor::new(package)).map_err(werr)?;
    let names: HashSet<String> = zin.file_names().flatten().map(|n| n.into_owned()).collect();
    let read = |zin: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str| -> Result<Option<String>> {
        match zin.by_name(name) {
            Ok(mut f) => {
                let mut s = String::new();
                f.read_to_string(&mut s)?;
                Ok(Some(s))
            }
            Err(zip::result::ZipError::FileNotFound) => Ok(None),
            Err(e) => Err(werr(e)),
        }
    };
    // New and changed parts by name.
    let mut replaced: Vec<(String, String)> = Vec::new();
    // Numbered after the VML drawings already there (of notes).
    let first = names.iter().filter_map(|n| number_at(n.strip_prefix("xl/drawings/vmlDrawing")?)).max().unwrap_or(0) + 1;
    for (k, (sheet_no, vml)) in (first..).zip(drawings) {
        let vml_name = format!("xl/drawings/vmlDrawing{k}.vml");
        let sheet_name = format!("xl/worksheets/sheet{sheet_no}.xml");
        let rels_name = format!("xl/worksheets/_rels/sheet{sheet_no}.xml.rels");
        let sheet = read(&mut zin, &sheet_name)?.ok_or_else(|| Error::Write(format!("{sheet_name} missing")))?;
        let rels = read(&mut zin, &rels_name)?;
        let target = format!("../drawings/{}", vml_name.trim_start_matches("xl/drawings/"));
        let (rels, rid) = add_relationship(rels.as_deref(), &target);
        let sheet =
            insert_legacy_drawing(&sheet, &rid).ok_or_else(|| Error::Write(format!("{sheet_name}: no place for the drawing")))?;
        replaced.push((sheet_name, sheet));
        replaced.push((rels_name, rels));
        replaced.push((vml_name, vml.clone()));
    }
    if let Some(ct) = read(&mut zin, "[Content_Types].xml")? {
        if !ct.contains("Extension=\"vml\"") {
            let default = format!("<Default Extension=\"vml\" ContentType=\"{VML_TYPE}\"/>");
            let at = ct.find("<Default").or_else(|| ct.find("<Override")).or_else(|| ct.find("</Types>")).unwrap_or(ct.len());
            let ct = format!("{}{default}{}", ct.get(..at).unwrap_or(""), ct.get(at..).unwrap_or(""));
            replaced.push(("[Content_Types].xml".to_string(), ct));
        }
    }
    let mut zout = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(package.len() + 64 * 1024)));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut written: HashSet<String> = HashSet::new();
    for i in 0..zin.len() {
        let f = zin.by_index_raw(i).map_err(werr)?;
        let name = f.name().map_err(werr)?.to_string();
        if let Some((_, text)) = replaced.iter().find(|(n, _)| *n == name) {
            drop(f);
            zout.start_file(name.as_str(), opts).map_err(werr)?;
            zout.write_all(text.as_bytes())?;
            written.insert(name);
        } else {
            zout.raw_copy_file(f).map_err(werr)?;
        }
    }
    for (name, text) in &replaced {
        if !written.contains(name) {
            zout.start_file(name.as_str(), opts).map_err(werr)?;
            zout.write_all(text.as_bytes())?;
            written.insert(name.clone());
        }
    }
    Ok(zout.finish().map_err(werr)?.into_inner())
}

/// Split a link like `'Other sheet'!$D$3` into (sheet name, row, col).
pub(crate) fn parse_link(link: &str) -> Option<(Option<String>, u32, u32)> {
    let link = link.trim().trim_start_matches('=');
    let (sheet, cell) = match link.rsplit_once('!') {
        Some((s, c)) => {
            let s = s
                .strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
                .map(|s| s.replace("''", "'"))
                .unwrap_or_else(|| s.to_string());
            (Some(s), c)
        }
        None => (None, link),
    };
    let (row, col) = crate::layout::parse_ref(cell)?;
    Some((sheet, row, col))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_checkboxes_and_skips_notes() {
        let vml = r##"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel">
 <v:shape id="_x0000_s5135" type="#_x0000_t201"><v:textbox><div style='text-align:left'><font face="Tahoma" size="160">Ja</font></div></v:textbox>
  <x:ClientData ObjectType="Checkbox"><x:Anchor>
    3, 23, 2, 0, 4, 24, 2, 42</x:Anchor><x:NoThreeD/><x:Checked>1</x:Checked></x:ClientData></v:shape>
 <v:shape id="_x0000_s5136"><v:textbox><div><font>A &amp; B<br>C</font></div></v:textbox>
  <x:ClientData ObjectType="Checkbox"><x:Anchor>0, 1, 5, 2, 1, 3, 6, -2</x:Anchor><x:FmlaLink>'My sheet'!$B$2</x:FmlaLink></x:ClientData></v:shape>
 <v:shape id="_x0000_s1025"><x:ClientData ObjectType="Note"><x:Row>1</x:Row></x:ClientData></v:shape>
 <v:shape id="_x0000_s1026"><x:ClientData ObjectType="Button"><x:Anchor>0, 1, 5, 2, 1, 3, 5, 18</x:Anchor></x:ClientData></v:shape>
</xml>"##;
        let c = read_vml(vml);
        assert_eq!(c.others, 1);
        assert_eq!(c.checkboxes.len(), 2);
        let a = &c.checkboxes[0];
        assert_eq!((a.label.as_str(), a.checked, a.link.as_deref()), ("Ja", 1, None));
        assert_eq!(a.from, Anchor { row: 2, col: 3, dx: 23.0, dy: 0.0 });
        assert_eq!(a.to, Anchor { row: 2, col: 4, dx: 24.0, dy: 42.0 });
        let b = &c.checkboxes[1];
        assert_eq!((b.label.as_str(), b.checked, b.link.as_deref()), ("A & B\nC", 0, Some("'My sheet'!$B$2")));
        assert_eq!(parse_link(b.link.as_deref().unwrap_or("")), Some((Some("My sheet".into()), 1, 1)));
        assert_eq!(parse_link("$D$3"), Some((None, 2, 3)));
    }

    #[test]
    fn written_vml_reads_back() {
        let b = Checkbox {
            from: Anchor { row: 2, col: 3, dx: 23.0, dy: 0.0 },
            to: Anchor { row: 2, col: 4, dx: 24.0, dy: 42.0 },
            label: "Ja & <nee>".into(),
            checked: 0,
            link: Some("$H$1".into()),
        };
        let vml = write_vml(&[(b.clone(), 1)], &[1], 1025, &|c| c as f32 * 64.0, &|r| r as f32 * 20.0);
        let back = read_vml(&vml);
        assert_eq!(back.others, 0);
        assert_eq!(back.checkboxes, vec![Checkbox { checked: 1, ..b }]);
    }

    #[test]
    fn control_twins_are_not_shapes() {
        let twin = r#"<xdr:wsDr><mc:AlternateContent><mc:Choice Requires="a14"><xdr:twoCellAnchor><xdr:grpSp><xdr:sp><xdr:nvSpPr>
<xdr:cNvPr id="1" name="Check Box 1"><a:extLst><a:ext><a14:compatExt spid="_x0000_s1025"/></a:ext></a:extLst></xdr:cNvPr></xdr:nvSpPr>
<xdr:txBody><a:p><a:r><a:t>Ja</a:t></a:r></a:p></xdr:txBody></xdr:sp></xdr:grpSp></xdr:twoCellAnchor></mc:Choice></mc:AlternateContent></xdr:wsDr>"#;
        assert!(!drawing_has_shapes(twin));
        let text_box = r#"<xdr:wsDr><xdr:twoCellAnchor><xdr:sp><xdr:nvSpPr><xdr:cNvPr id="2" name="TextBox 1"/></xdr:nvSpPr>
<xdr:txBody><a:p><a:r><a:t>Hi</a:t></a:r></a:p></xdr:txBody></xdr:sp></xdr:twoCellAnchor></xdr:wsDr>"#;
        assert!(drawing_has_shapes(text_box));
        assert!(drawing_has_shapes(
            r#"<xdr:wsDr><xdr:twoCellAnchor><xdr:pic><a:blip/></xdr:pic></xdr:twoCellAnchor></xdr:wsDr>"#
        ));
    }

    #[test]
    fn legacy_drawing_goes_before_extensions() {
        let s = r#"<worksheet xmlns="m" xmlns:r="r"><sheetData/><pageMargins left="0.7"/><extLst/></worksheet>"#;
        let out = insert_legacy_drawing(s, "rId3").unwrap_or_default();
        assert_eq!(
            out,
            r#"<worksheet xmlns="m" xmlns:r="r"><sheetData/><pageMargins left="0.7"/><legacyDrawing r:id="rId3"/><extLst/></worksheet>"#
        );
        let (rels, id) = add_relationship(
            Some(r#"<Relationships><Relationship Id="rId1" Target="x"/></Relationships>"#),
            "../drawings/vmlDrawing1.vml",
        );
        assert_eq!(id, "rId2");
        assert!(rels.ends_with(r#"Target="../drawings/vmlDrawing1.vml"/></Relationships>"#));
    }

    #[test]
    fn anchors_out_of_range_are_refused() {
        let ok = parse_anchor("1, 2, 3, 4, 5, 6, 7, 8");
        assert_eq!(ok.map(|(f, t)| (f.col, f.dx, f.row, f.dy, t.col, t.dx, t.row, t.dy)), Some((1, 2.0, 3, 4.0, 5, 6.0, 7, 8.0)));
        assert_eq!(parse_anchor("1, 2, 3, 4, 5, 6, 7"), None);
        assert_eq!(parse_anchor("1, NaN, 3, 4, 5, 6, 7, 8"), None);
        assert_eq!(parse_anchor("-1, 0, 0, 0, 0, 0, 0, 0"), None);
        let last = crate::MAX_COLS - 1;
        assert!(parse_anchor(&format!("{last}, 0, 0, 0, {last}, 0, 0, 0")).is_some());
        assert_eq!(parse_anchor(&format!("{}, 0, 0, 0, 0, 0, 0, 0", crate::MAX_COLS)), None);
        assert_eq!(parse_anchor(&format!("0, 0, {}, 0, 0, 0, 0, 0", crate::MAX_ROWS)), None);
    }

    #[test]
    fn labels_keep_line_breaks_only_inside_the_text_box() {
        let vml = r#"<xml><v:shape><v:textbox><div>A<br/>B<i/>C<br></br>D</div></v:textbox>
<x:ClientData ObjectType="Checkbox"><x:Anchor>0, 0, 0, 0, 1, 0, 1, 0</x:Anchor><x:Checked>2</x:Checked></x:ClientData></v:shape>
<v:shape><v:textbox>X</v:textbox><x:ClientData ObjectType="Checkbox"><x:Anchor>bad</x:Anchor></x:ClientData></v:shape>
<v:shape><x:ClientData ObjectType="Checkbox"><x:Anchor>0, 0, 0, 0, 1, 0, 1, 0</x:Anchor><x:Checked>7</x:Checked></x:ClientData></v:shape></xml>"#;
        let c = read_vml(vml);
        // A check box whose position cannot be read is not shown, and counted as not kept.
        assert_eq!(c.others, 1);
        assert_eq!(c.checkboxes.len(), 2);
        assert_eq!((c.checkboxes[0].label.as_str(), c.checkboxes[0].checked), ("A\nBC\nD", 2));
        assert_eq!((c.checkboxes[1].label.as_str(), c.checkboxes[1].checked), ("", 2));
    }

    #[test]
    fn shapes_in_fallbacks_and_control_twins_do_not_count() {
        let twin = r#"<xdr:sp><xdr:spPr><a:xfrm></a:xfrm></xdr:spPr><xdr:nvSpPr><xdr:cNvPr id="1"><a:ext><a14:compatExt spid="s"/></a:ext></xdr:cNvPr></xdr:nvSpPr><xdr:sp></xdr:sp></xdr:sp>"#;
        let text_box = r#"<xdr:sp><xdr:nvSpPr><xdr:cNvPr id="2"/></xdr:nvSpPr></xdr:sp>"#;
        let has = |body: &str| drawing_has_shapes(&format!("<xdr:wsDr><xdr:twoCellAnchor>{body}</xdr:twoCellAnchor></xdr:wsDr>"));
        assert!(!has(twin));
        // Elements that end inside a fallback do not count either.
        assert!(!has(
            r#"<xdr:sp><mc:AlternateContent><mc:Fallback><a:x></a:x></mc:Fallback></mc:AlternateContent><a14:compatExt/></xdr:sp>"#
        ));
        assert!(has(text_box));
        assert!(has(&format!("{twin}{text_box}")));
        assert!(!has(""));
        for shape in ["pic", "graphicFrame", "cxnSp", "sp"] {
            assert!(has(&format!("<xdr:{shape}/>")), "{shape}");
            let fallback = format!("<mc:AlternateContent><mc:Choice>{twin}</mc:Choice><mc:Fallback><xdr:{shape}/><xdr:{shape}><a:b/></xdr:{shape}></mc:Fallback></mc:AlternateContent>");
            assert!(!has(&fallback), "{shape} in a fallback");
            assert!(has(&format!("{fallback}<xdr:{shape}/>")), "{shape} after a fallback");
        }
        for shape in ["pic", "graphicFrame", "cxnSp"] {
            assert!(has(&format!("<xdr:{shape}><a:b/></xdr:{shape}>")), "{shape}");
        }
    }

    #[test]
    fn written_shapes_are_placed_by_their_anchor() {
        let b = Checkbox {
            from: Anchor { row: 2, col: 3, dx: 20.0, dy: 4.0 },
            to: Anchor { row: 2, col: 4, dx: 24.0, dy: 40.0 },
            ..Checkbox::default()
        };
        let vml = write_vml(&[(b, 0)], &[1], 1025, &|c| c as f32 * 64.0, &|r| r as f32 * 20.0);
        // Points: (3 * 64 + 20) * 0.75 = 159, (2 * 20 + 4) * 0.75 = 33, to (4 * 64 + 24) * 0.75 = 210
        // and (2 * 20 + 40) * 0.75 = 60.
        assert!(vml.contains("margin-left:159.0pt;margin-top:33.0pt;width:51.0pt;height:27.0pt"), "{vml}");
        assert!(!vml.contains("Checked"));
    }

    fn package(note: bool) -> Vec<u8> {
        let mut book = rust_xlsxwriter::Workbook::new();
        for i in 0..2 {
            let ws = book.add_worksheet();
            if i == 0 && note {
                ws.insert_note(0, 0, &rust_xlsxwriter::Note::new("n")).unwrap();
            }
        }
        book.save_to_buffer().unwrap()
    }

    fn parts(package: &[u8]) -> Vec<(String, String)> {
        let mut zip = zip::ZipArchive::new(Cursor::new(package)).unwrap();
        (0..zip.len())
            .map(|i| {
                let mut f = zip.by_index(i).unwrap();
                let mut s = String::new();
                f.read_to_string(&mut s).unwrap();
                (f.name().unwrap().to_string(), s)
            })
            .collect()
    }

    #[test]
    fn vml_drawings_are_added_after_the_ones_of_notes() {
        let part =
            |p: &[(String, String)], name: &str| p.iter().find(|(n, _)| n == name).map(|(_, t)| t.clone()).unwrap_or_default();
        let out = add_vml_drawings(&package(false), &[(1, "<a/>".into()), (2, "<b/>".into())]).unwrap();
        let p = parts(&out);
        assert_eq!(
            (part(&p, "xl/drawings/vmlDrawing1.vml"), part(&p, "xl/drawings/vmlDrawing2.vml")),
            ("<a/>".into(), "<b/>".into())
        );
        assert_eq!(part(&p, "[Content_Types].xml").matches("Extension=\"vml\"").count(), 1);
        assert!(part(&p, "xl/worksheets/_rels/sheet2.xml.rels").contains(r#"Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing" Target="../drawings/vmlDrawing2.vml""#));
        assert!(part(&p, "xl/worksheets/sheet1.xml").contains(r#"<legacyDrawing r:id="rId1"/>"#));

        let with_note = package(true);
        let before = parts(&with_note);
        let out = add_vml_drawings(&with_note, &[(1, "<a/>".into())]).unwrap();
        let p = parts(&out);
        assert_eq!(p.len(), before.len() + 1);
        assert_eq!(part(&p, "xl/drawings/vmlDrawing2.vml"), "<a/>");
        assert_eq!(part(&p, "xl/drawings/vmlDrawing1.vml"), part(&before, "xl/drawings/vmlDrawing1.vml"));
        assert_eq!(part(&p, "[Content_Types].xml").matches("Extension=\"vml\"").count(), 1);
        let rels = part(&p, "xl/worksheets/_rels/sheet1.xml.rels");
        assert!(rels.contains(r#"Target="../drawings/vmlDrawing2.vml""#), "{rels}");
        assert_eq!(
            rels.matches("Id=\"rId").count(),
            part(&before, "xl/worksheets/_rels/sheet1.xml.rels").matches("Id=\"rId").count() + 1
        );
        assert!(add_vml_drawings(&with_note, &[(3, "<c/>".into())]).is_err());
    }

    #[test]
    fn relationship_ids_follow_the_highest() {
        let (rels, id) = add_relationship(
            Some(r#"<Relationships><Relationship Id="rId9" Target="x"/><Relationship Id="rId10" Target="y"/></Relationships>"#),
            "t",
        );
        assert_eq!(id, "rId11");
        assert!(rels.contains(r#"<Relationship Id="rId11" "#));
        assert_eq!(add_relationship(None, "t").1, "rId1");
        assert_eq!(number_at("12ab"), Some(12));
        assert_eq!(number_at("ab"), None);
    }
}
