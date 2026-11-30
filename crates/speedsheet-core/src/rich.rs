//! Rich text: a cell whose text has parts in another font (a bold word, a red sentence), read
//! from the shared strings or an inline string of an xlsx and written back as such.

use std::collections::HashMap;
use std::io::BufRead;
use std::sync::Arc;

use quick_xml::events::Event;
use quick_xml::Reader;
use serde::Serialize;

use crate::layout::{attr, color_of, push_entity};
use crate::style::CellStyle;
use crate::value::Value;

/// The font of a run. A run without one (`TextRun::font` None) has the cell's font.
#[derive(Clone, Debug, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunFont {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub strike: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub superscript: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub subscript: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_name: Option<Arc<str>>,
    /// Points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    /// 0xRRGGBB
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TextRun {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<RunFont>,
}

/// Text in runs; `value` is the whole text, what formulas, search and sorting see.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RichText {
    #[serde(skip)]
    pub value: Value,
    pub runs: Vec<TextRun>,
}

impl RichText {
    /// None when no run has a font of its own: then it is plain text.
    pub fn new(runs: Vec<TextRun>) -> Option<RichText> {
        if !runs.iter().any(|r| r.font.is_some()) {
            return None;
        }
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        Some(RichText { value: Value::text(text), runs })
    }

    pub fn text(&self) -> &str {
        match &self.value {
            Value::Text(t) => t,
            _ => "",
        }
    }
}

fn flag(e: &quick_xml::events::BytesStart) -> bool {
    attr(e, "val").is_none_or(|v| v != "0" && v != "false")
}

/// Read the runs of an `<si>` or `<is>` element whose start tag was just read, up to its end tag.
/// Returns None for plain text.
pub(crate) fn read_runs<R: BufRead>(x: &mut Reader<R>, buf: &mut Vec<u8>) -> Option<RichText> {
    let mut runs: Vec<TextRun> = Vec::new();
    let mut run: Option<TextRun> = None;
    let mut plain = String::new();
    let mut in_rpr = false;
    let mut in_t = false;
    let mut phonetic = 0usize;
    let mut depth = 1usize;
    loop {
        buf.clear();
        let ev = match x.read_event_into(buf) {
            // Cut off before the end tag.
            Ok(Event::Eof) | Err(_) => return None,
            Ok(ev) => ev,
        };
        match ev {
            Event::Start(e) => {
                depth += 1;
                match e.local_name().as_ref() {
                    "rPh" => phonetic += 1,
                    _ if phonetic > 0 => {}
                    "r" => run = Some(TextRun { text: String::new(), font: None }),
                    "rPr" => {
                        in_rpr = true;
                        if let Some(r) = run.as_mut() {
                            r.font = Some(RunFont::default());
                        }
                    }
                    "t" => in_t = true,
                    _ => {}
                }
            }
            Event::Empty(e) if in_rpr && phonetic == 0 => {
                let Some(f) = run.as_mut().and_then(|r| r.font.as_mut()) else { continue };
                match e.local_name().as_ref() {
                    "b" => f.bold = flag(&e),
                    "i" => f.italic = flag(&e),
                    "strike" => f.strike = flag(&e),
                    "u" => f.underline = attr(&e, "val").is_none_or(|v| v != "none"),
                    "sz" => f.font_size = attr(&e, "val").and_then(|v| v.trim().parse::<f32>().ok()).filter(|s| *s > 0.0),
                    // Black is the automatic text color, as for cell formats (light in dark mode).
                    "color" => f.color = color_of(&e).filter(|&c| c != 0),
                    "rFont" => f.font_name = attr(&e, "val").map(|v| Arc::from(v.as_ref())),
                    "vertAlign" => {
                        let v = attr(&e, "val");
                        f.superscript = v.as_deref() == Some("superscript");
                        f.subscript = v.as_deref() == Some("subscript");
                    }
                    _ => {}
                }
            }
            Event::Text(t) if in_t && phonetic == 0 => match run.as_mut() {
                Some(r) => r.text.push_str(&t),
                None => plain.push_str(&t),
            },
            Event::GeneralRef(g) if in_t && phonetic == 0 => match run.as_mut() {
                Some(r) => push_entity(&mut r.text, &g),
                None => push_entity(&mut plain, &g),
            },
            Event::End(e) => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                match e.local_name().as_ref() {
                    "rPh" => phonetic = phonetic.saturating_sub(1),
                    _ if phonetic > 0 => {}
                    "rPr" => in_rpr = false,
                    "t" => in_t = false,
                    "r" => runs.extend(run.take()),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if !plain.is_empty() {
        runs.insert(0, TextRun { text: plain, font: None });
    }
    // XML reads line ends as "\n" (and so does calamine).
    for r in runs.iter_mut() {
        if r.text.contains('\r') {
            r.text = r.text.replace("\r\n", "\n").replace('\r', "\n");
        }
    }
    RichText::new(runs)
}

/// The rich entries of the shared strings, by index.
pub(crate) fn read_shared<R: BufRead>(r: R) -> HashMap<u32, Arc<RichText>> {
    let mut out = HashMap::new();
    let mut x = crate::layout::xml(r);
    let mut buf = Vec::new();
    let mut i: u32 = 0;
    loop {
        buf.clear();
        let ev = match x.read_event_into(&mut buf) {
            Ok(Event::Eof) | Err(_) => break,
            Ok(ev) => ev,
        };
        match ev {
            Event::Start(e) if e.local_name().as_ref() == "si" => {
                if let Some(rt) = read_runs(&mut x, &mut buf) {
                    out.insert(i, Arc::new(rt));
                }
                i += 1;
            }
            Event::Empty(e) if e.local_name().as_ref() == "si" => i += 1,
            _ => {}
        }
    }
    out
}

/// A run's font as a format for rust_xlsxwriter. Runs without a font of their own get the cell's.
pub(crate) fn run_format(font: Option<&RunFont>, cell: Option<&CellStyle>) -> rust_xlsxwriter::Format {
    use rust_xlsxwriter::{Color, Format, FormatScript, FormatUnderline};
    let f = match font {
        Some(f) => f.clone(),
        None => match cell {
            Some(s) => RunFont {
                bold: s.bold,
                italic: s.italic,
                underline: s.underline,
                strike: s.strike,
                font_name: s.font_name.clone(),
                font_size: s.font_size,
                color: s.color,
                ..Default::default()
            },
            None => return Format::new(),
        },
    };
    let mut out = Format::new();
    if f.bold {
        out = out.set_bold();
    }
    if f.italic {
        out = out.set_italic();
    }
    if f.underline {
        out = out.set_underline(FormatUnderline::Single);
    }
    if f.strike {
        out = out.set_font_strikethrough();
    }
    if f.superscript {
        out = out.set_font_script(FormatScript::Superscript);
    } else if f.subscript {
        out = out.set_font_script(FormatScript::Subscript);
    }
    if let Some(n) = &f.font_name {
        out = out.set_font_name(n.as_ref());
    }
    if let Some(s) = f.font_size {
        out = out.set_font_size(s as f64);
    }
    if let Some(c) = f.color {
        out = out.set_font_color(Color::RGB(c));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_strings_with_runs() {
        let sst = r#"<sst><si><t>plain</t></si><si><r><rPr><b/><sz val="10"/><color rgb="FFFF0000"/><rFont val="Calibri"/></rPr><t>Bold:</t></r><r><t xml:space="preserve"> rest &amp;
more</t></r><rPh><t>x</t></rPh></si><si/><si><r><rPr><i/><vertAlign val="superscript"/></rPr><t>2</t></r></si></sst>"#;
        let m = read_shared(sst.as_bytes());
        assert_eq!(m.len(), 2);
        let a = &m[&1];
        assert_eq!(a.text(), "Bold: rest &\nmore");
        assert_eq!(a.runs.len(), 2);
        let f = a.runs[0].font.clone().unwrap_or_default();
        assert!(f.bold && !f.italic);
        assert_eq!((f.font_size, f.color, f.font_name.as_deref()), (Some(10.0), Some(0xFF0000), Some("Calibri")));
        assert_eq!(a.runs[1].font, None);
        let b = &m[&3];
        assert!(b.runs[0].font.as_ref().is_some_and(|f| f.italic && f.superscript));
    }

    fn runs_of(si: &str) -> Vec<(String, Option<RunFont>)> {
        let m = read_shared(format!("<sst>{si}</sst>").as_bytes());
        m.get(&0).map(|r| r.runs.iter().map(|r| (r.text.clone(), r.font.clone())).collect()).unwrap_or_default()
    }

    fn font(f: impl FnOnce(&mut RunFont)) -> Option<RunFont> {
        let mut r = RunFont::default();
        f(&mut r);
        Some(r)
    }

    #[test]
    fn run_fonts() {
        let one = |rpr: &str| runs_of(&format!("<si><r><rPr>{rpr}</rPr><t>a</t></r></si>")).first().and_then(|r| r.1.clone());
        assert_eq!(one("<b/>"), font(|f| f.bold = true));
        assert_eq!(one(r#"<b val="1"/>"#), font(|f| f.bold = true));
        assert_eq!(one(r#"<b val="0"/>"#), font(|_| {}));
        assert_eq!(one(r#"<i val="false"/>"#), font(|_| {}));
        assert_eq!(one("<strike/>"), font(|f| f.strike = true));
        assert_eq!(one("<u/>"), font(|f| f.underline = true));
        assert_eq!(one(r#"<u val="double"/>"#), font(|f| f.underline = true));
        assert_eq!(one(r#"<u val="none"/>"#), font(|_| {}));
        assert_eq!(one(r#"<sz val="0"/>"#), font(|_| {}));
        assert_eq!(one(r#"<color rgb="FF000000"/>"#), font(|_| {}));
        assert_eq!(one(r#"<vertAlign val="subscript"/>"#), font(|f| f.subscript = true));
        assert_eq!(one(r#"<vertAlign val="baseline"/>"#), font(|_| {}));
    }

    #[test]
    fn only_text_in_t_counts_and_phonetic_guides_are_skipped() {
        let bold = font(|f| f.bold = true);
        // Text and font elements outside their place are not part of the run.
        let r = runs_of("<si><r><rPr><b/></rPr><i/>x&amp;<t>a</t>y&amp;</r></si>");
        assert_eq!(r, vec![("a".to_string(), bold.clone())]);
        // A phonetic guide before the runs, and one inside a run's text.
        let r =
            runs_of(r#"<si><rPh sb="0"><t>x</t></rPh> <r><rPr><b/><rPh><i/></rPh></rPr><t>a<rPh><t>x</t></rPh>b</t></r></si>"#);
        assert_eq!(r, vec![("ab".to_string(), bold.clone())]);
        // Plain text before the runs is the first run.
        let r = runs_of("<si><t>p</t><r><rPr><b/></rPr><t>a</t></r></si>");
        assert_eq!(r, vec![("p".to_string(), None), ("a".to_string(), bold)]);
        // Cut off: not read.
        assert!(read_shared("<sst><si><r><rPr><b/></rPr><t>a</t></r>".as_bytes()).is_empty());
        // Other empty elements between the strings do not shift the indexes.
        let m = read_shared(r#"<sst><x/><si><r><rPr><b/></rPr><t>a</t></r></si></sst>"#.as_bytes());
        assert!(m.contains_key(&0));
    }

    #[test]
    fn runs_without_a_font_get_the_cells() {
        use rust_xlsxwriter::{Color, Format, FormatScript, FormatUnderline};
        let style = CellStyle {
            bold: true,
            italic: true,
            underline: true,
            strike: true,
            font_name: Some(Arc::from("Arial")),
            font_size: Some(9.0),
            color: Some(0x123456),
            ..CellStyle::default()
        };
        let full = Format::new()
            .set_bold()
            .set_italic()
            .set_underline(FormatUnderline::Single)
            .set_font_strikethrough()
            .set_font_name("Arial")
            .set_font_size(9.0)
            .set_font_color(Color::RGB(0x123456));
        assert_eq!(run_format(None, Some(&style)), full);
        assert_eq!(run_format(None, None), Format::new());
        let sup = RunFont { superscript: true, ..RunFont::default() };
        assert_eq!(run_format(Some(&sup), Some(&style)), Format::new().set_font_script(FormatScript::Superscript));
        let sub = RunFont { subscript: true, ..RunFont::default() };
        assert_eq!(run_format(Some(&sub), None), Format::new().set_font_script(FormatScript::Subscript));
    }
}
