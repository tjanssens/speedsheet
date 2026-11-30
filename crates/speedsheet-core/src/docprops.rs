//! Document properties: title, author, company and the custom properties, which also hold
//! sensitivity labels (`MSIP_Label_...`) and SharePoint metadata. Kept, so saving does not strip
//! a "Confidential" label or a document's title.

use std::io::{Read, Seek};

use quick_xml::events::Event;

use crate::layout::{push_entity, read_entry, xml};

#[derive(Clone, Debug, PartialEq)]
pub enum PropValue {
    Text(String),
    Int(i32),
    Number(f64),
    Bool(bool),
    /// ISO 8601 date and time in UTC (`2025-12-16T10:50:29Z`).
    Date(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DocProps {
    pub title: Option<String>,
    pub subject: Option<String>,
    pub author: Option<String>,
    pub manager: Option<String>,
    pub company: Option<String>,
    pub category: Option<String>,
    pub keywords: Option<String>,
    pub comment: Option<String>,
    pub status: Option<String>,
    pub hyperlink_base: Option<String>,
    pub custom: Vec<(String, PropValue)>,
}

/// (element, text) of a core or app property.
type Simple = (String, String);
/// (name, value type, text) of a custom property.
type Custom = (String, String, String);
/// Sets one text property of the written document properties.
type Setter = fn(rust_xlsxwriter::DocProperties, String) -> rust_xlsxwriter::DocProperties;

/// The text of each element of a properties part, by local name, in order: (element, text) for
/// the simple ones, and for custom properties (name, value type, text).
fn elements(part: &str) -> (Vec<Simple>, Vec<Custom>) {
    let mut simple = Vec::new();
    let mut custom = Vec::new();
    let mut x = xml(part.as_bytes());
    let mut buf = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut text = String::new();
    let mut prop: Option<String> = None;
    loop {
        let ev = match x.read_event_into(&mut buf) {
            Ok(Event::Eof) | Err(_) => break,
            Ok(ev) => ev,
        };
        match ev {
            Event::Start(e) => {
                let n = e.local_name().as_ref().to_string();
                if n == "property" {
                    prop = crate::layout::attr(&e, "name").map(|v| v.into_owned());
                }
                stack.push(n);
                text.clear();
            }
            Event::Text(t) => text.push_str(&t),
            Event::GeneralRef(g) => push_entity(&mut text, &g),
            Event::End(_) => {
                let Some(n) = stack.pop() else { break };
                match stack.len() {
                    // Children of the root: core and app properties (and <property>, unused).
                    1 => simple.push((n, std::mem::take(&mut text))),
                    // The value inside a custom <property> (set at its start; only custom
                    // properties have elements this deep).
                    2 => {
                        if let Some(name) = &prop {
                            custom.push((name.clone(), n, std::mem::take(&mut text)));
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        buf.clear();
    }
    (simple, custom)
}

/// Read the properties of an xlsx package.
pub(crate) fn read<R: Read + Seek>(zip: &mut zip::ZipArchive<R>) -> DocProps {
    let mut p = DocProps::default();
    let some = |s: String| Some(s).filter(|s| !s.is_empty());
    for part in ["docProps/core.xml", "docProps/app.xml"] {
        let Some(text) = read_entry(zip, part) else { continue };
        for (name, value) in elements(&text).0 {
            let slot = match name.as_str() {
                "title" => &mut p.title,
                "subject" => &mut p.subject,
                "creator" => &mut p.author,
                "keywords" => &mut p.keywords,
                "description" => &mut p.comment,
                "category" => &mut p.category,
                "contentStatus" => &mut p.status,
                "Manager" => &mut p.manager,
                "Company" => &mut p.company,
                "HyperlinkBase" => &mut p.hyperlink_base,
                _ => continue,
            };
            *slot = some(value);
        }
    }
    if let Some(text) = read_entry(zip, "docProps/custom.xml") {
        for (name, kind, value) in elements(&text).1 {
            let v = value.trim();
            let value = match kind.as_str() {
                "i1" | "i2" | "i4" | "int" | "ui1" | "ui2" => v.parse().map(PropValue::Int).unwrap_or(PropValue::Text(value)),
                "r4" | "r8" | "decimal" => v.parse().map(PropValue::Number).unwrap_or(PropValue::Text(value)),
                "bool" => PropValue::Bool(v == "true" || v == "1"),
                "filetime" | "date" => PropValue::Date(v.to_string()),
                _ => PropValue::Text(value),
            };
            p.custom.push((name, value));
        }
    }
    p
}

impl DocProps {
    pub(crate) fn to_xlsx(&self) -> rust_xlsxwriter::DocProperties {
        let mut d = rust_xlsxwriter::DocProperties::new();
        let fields: [(&Option<String>, Setter); 10] = [
            (&self.title, |d, v| d.set_title(v)),
            (&self.subject, |d, v| d.set_subject(v)),
            (&self.author, |d, v| d.set_author(v)),
            (&self.manager, |d, v| d.set_manager(v)),
            (&self.company, |d, v| d.set_company(v)),
            (&self.category, |d, v| d.set_category(v)),
            (&self.keywords, |d, v| d.set_keywords(v)),
            (&self.comment, |d, v| d.set_comment(v)),
            (&self.status, |d, v| d.set_status(v)),
            (&self.hyperlink_base, |d, v| d.set_hyperlink_base(v)),
        ];
        for (value, set) in fields {
            if let Some(v) = value {
                d = set(d, v.clone());
            }
        }
        for (name, value) in &self.custom {
            d = match value {
                PropValue::Text(t) => d.set_custom_property(name.as_str(), t.as_str()),
                PropValue::Int(i) => d.set_custom_property(name.as_str(), *i),
                PropValue::Number(n) => d.set_custom_property(name.as_str(), *n),
                PropValue::Bool(b) => d.set_custom_property(name.as_str(), *b),
                PropValue::Date(s) => match chrono::DateTime::parse_from_rfc3339(s) {
                    Ok(t) => d.set_custom_property(name.as_str(), &t.with_timezone(&chrono::Utc)),
                    Err(_) => d.set_custom_property(name.as_str(), s.as_str()),
                },
            };
        }
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_custom_and_core_properties() {
        let custom = r#"<Properties xmlns:vt="v"><property fmtid="{D5}" pid="2" name="MSIP_Label_x_Name"><vt:lpwstr>Gewoon &amp; intern</vt:lpwstr></property><property pid="3" name="Count"><vt:i4>7</vt:i4></property><property pid="4" name="Ok"><vt:bool>true</vt:bool></property><property pid="5" name="When"><vt:filetime>2025-12-16T10:50:29Z</vt:filetime></property></Properties>"#;
        let (_, c) = elements(custom);
        assert_eq!(c[0], ("MSIP_Label_x_Name".to_string(), "lpwstr".to_string(), "Gewoon & intern".to_string()));
        assert_eq!(c.len(), 4);
        let core = r#"<cp:coreProperties xmlns:cp="c" xmlns:dc="d"><dc:title>DPIA</dc:title><dc:creator>An</dc:creator></cp:coreProperties>"#;
        assert_eq!(elements(core).0, vec![("title".to_string(), "DPIA".to_string()), ("creator".to_string(), "An".to_string())]);
    }

    fn zip_of(parts: &[(&str, &str)]) -> zip::ZipArchive<std::io::Cursor<Vec<u8>>> {
        use std::io::Write;
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, text) in parts {
            z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(text.as_bytes()).unwrap();
        }
        zip::ZipArchive::new(std::io::Cursor::new(z.finish().unwrap().into_inner())).unwrap()
    }

    #[test]
    fn every_property_survives_a_save() {
        let all = DocProps {
            title: Some("T".into()),
            subject: Some("S".into()),
            author: Some("A".into()),
            manager: Some("M".into()),
            company: Some("C".into()),
            category: Some("Cat".into()),
            keywords: Some("K".into()),
            comment: Some("D".into()),
            status: Some("St".into()),
            hyperlink_base: Some("https://x".into()),
            custom: vec![
                ("t".into(), PropValue::Text("x".into())),
                ("i".into(), PropValue::Int(-4)),
                ("n".into(), PropValue::Number(1.5)),
                ("b".into(), PropValue::Bool(true)),
                ("f".into(), PropValue::Bool(false)),
                ("d".into(), PropValue::Date("2025-12-16T10:50:29Z".into())),
            ],
        };
        let mut book = rust_xlsxwriter::Workbook::new();
        book.add_worksheet();
        book.set_properties(&all.to_xlsx());
        let bytes = book.save_to_buffer().unwrap();
        let back = read(&mut zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap());
        assert_eq!(back, all);
    }

    #[test]
    fn custom_values_of_other_writers() {
        let custom = r#"<Properties><property name="one"><vt:bool>1</vt:bool></property><property name="zero"><vt:bool>0</vt:bool></property><property name="odd"><vt:i4>x</vt:i4></property><property name="r"><vt:r8>y</vt:r8></property><property name="u"><vt:ui2> 7 </vt:ui2></property><property name="v"><vt:vector><vt:lpwstr>a</vt:lpwstr></vt:vector></property></Properties>"#;
        let p = read(&mut zip_of(&[
            ("docProps/custom.xml", custom),
            ("docProps/core.xml", "<c><title></title><subject>S</subject></c>"),
        ]));
        assert_eq!(
            p.custom,
            vec![
                ("one".to_string(), PropValue::Bool(true)),
                ("zero".to_string(), PropValue::Bool(false)),
                ("odd".to_string(), PropValue::Text("x".into())),
                ("r".to_string(), PropValue::Text("y".into())),
                ("u".to_string(), PropValue::Int(7)),
                ("v".to_string(), PropValue::Text("a".into())),
            ]
        );
        assert_eq!((p.title, p.subject), (None, Some("S".to_string())));
        // A bad date is kept as text.
        let d = DocProps { custom: vec![("d".into(), PropValue::Date("gisteren".into()))], ..DocProps::default() };
        let mut book = rust_xlsxwriter::Workbook::new();
        book.add_worksheet();
        book.set_properties(&d.to_xlsx());
        let back = read(&mut zip::ZipArchive::new(std::io::Cursor::new(book.save_to_buffer().unwrap())).unwrap());
        assert_eq!(back.custom, vec![("d".to_string(), PropValue::Text("gisteren".into()))]);
    }
}
