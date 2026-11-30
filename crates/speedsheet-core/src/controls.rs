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
        match x.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                "shape" => {
                    kind = None;
                    label.clear();
                    anchor = None;
                    checked = 0;
                    link = None;
                }
                "textbox" => in_textbox = true,
                "br" if in_textbox => label.push('\n'),
                "ClientData" => kind = attr(&e, "ObjectType").map(|v| v.into_owned()),
                "Anchor" => field = Some("anchor"),
                "Checked" => field = Some("checked"),
                "FmlaLink" => field = Some("link"),
                _ => {}
            },
            Ok(Event::Empty(e)) => {
                if e.local_name().as_ref() == "br" && in_textbox {
                    label.push('\n');
                }
            }
            Ok(Event::Text(t)) => {
                if field.is_some() {
                    text.push_str(&t);
                } else if in_textbox {
                    label.push_str(&t);
                }
            }
            Ok(Event::GeneralRef(g)) => {
                if field.is_some() {
                    push_entity(&mut text, &g);
                } else if in_textbox {
                    push_entity(&mut label, &g);
                }
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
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
            Ok(Event::Eof) | Err(_) => break,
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
        match x.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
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
            Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                _ if fallback > 0 => {}
                "compatExt" if sp_depth > 0 => twin = true,
                "pic" | "graphicFrame" | "cxnSp" | "sp" => return true,
                _ => {}
            },
            Ok(Event::End(e)) => match e.local_name().as_ref() {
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
            Ok(Event::Eof) | Err(_) => return false,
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

/// Add a relationship to a .rels part (or make the part), returning it and the new id.
fn add_relationship(rels: Option<&str>, target: &str) -> (String, String) {
    let base = rels.unwrap_or(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"></Relationships>",
    );
    let mut n = 1;
    while base.contains(&format!("Id=\"rId{n}\"")) {
        n += 1;
    }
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
    let mut k = 1;
    for (sheet_no, vml) in drawings {
        while names.contains(&format!("xl/drawings/vmlDrawing{k}.vml")) {
            k += 1;
        }
        let vml_name = format!("xl/drawings/vmlDrawing{k}.vml");
        k += 1;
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
}
