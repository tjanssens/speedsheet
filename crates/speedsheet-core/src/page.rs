//! Print settings of a sheet (orientation, paper, scale, fit to page, margins, centering) and its
//! tab color: read from the worksheet XML and written back, so saving keeps how a sheet prints.

use quick_xml::events::BytesStart;
use serde::Serialize;

use crate::layout::{attr, attr_true, color_of};

/// How a sheet prints. Everything is optional: `None`/`false` is Excel's default.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSetup {
    pub landscape: bool,
    /// Excel's paper size code (1 = Letter, 9 = A4).
    pub paper: Option<u8>,
    /// Print scale in percent (10..=400).
    pub scale: Option<u16>,
    /// Fit to (pages wide, pages tall); 0 = as many as needed.
    pub fit: Option<(u16, u16)>,
    /// Left, right, top, bottom, header, footer in inches.
    pub margins: Option<[f64; 6]>,
    pub center_h: bool,
    pub center_v: bool,
    pub gridlines: bool,
    pub headings: bool,
    pub black_and_white: bool,
    /// Print pages over, then down (Excel's default is down, then over).
    pub over_then_down: bool,
    pub first_page: Option<u16>,
}

/// What the sheet XML says, gathered while it is read. `fitToPage` (in `<sheetPr>`) and the fit
/// sizes (in `<pageSetup>`) come apart.
#[derive(Debug, Default)]
pub(crate) struct PageReader {
    pub page: PageSetup,
    fit_to_page: bool,
    fit: (u16, u16),
    pub tab_color: Option<u32>,
}

fn u16_attr(e: &BytesStart, name: &str) -> Option<u16> {
    attr(e, name).and_then(|v| v.trim().parse().ok())
}

impl PageReader {
    /// Look at one element of the worksheet; returns false when it is not a page element.
    pub fn element(&mut self, name: &str, e: &BytesStart) -> bool {
        let p = &mut self.page;
        match name {
            "pageSetUpPr" => self.fit_to_page = attr_true(e, "fitToPage"),
            "tabColor" => self.tab_color = color_of(e),
            "pageSetup" => {
                p.landscape = attr(e, "orientation").is_some_and(|v| v == "landscape");
                p.paper = u16_attr(e, "paperSize").and_then(|v| u8::try_from(v).ok()).filter(|&v| v != 1);
                p.scale = u16_attr(e, "scale").filter(|&v| v != 100).map(|v| v.clamp(10, 400));
                self.fit = (u16_attr(e, "fitToWidth").unwrap_or(1), u16_attr(e, "fitToHeight").unwrap_or(1));
                p.black_and_white = attr_true(e, "blackAndWhite");
                p.over_then_down = attr(e, "pageOrder").is_some_and(|v| v == "overThenDown");
                if attr_true(e, "useFirstPageNumber") {
                    p.first_page = u16_attr(e, "firstPageNumber");
                }
            }
            "printOptions" => {
                p.center_h = attr_true(e, "horizontalCentered");
                p.center_v = attr_true(e, "verticalCentered");
                p.gridlines = attr_true(e, "gridLines");
                p.headings = attr_true(e, "headings");
            }
            "pageMargins" => {
                let m = |n: &str, d: f64| {
                    attr(e, n).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(d)
                };
                // Excel's defaults ("Normal" margins).
                let v = [m("left", 0.7), m("right", 0.7), m("top", 0.75), m("bottom", 0.75), m("header", 0.3), m("footer", 0.3)];
                // Parsed from the same decimal text, so exactly equal.
                p.margins = (v != [0.7, 0.7, 0.75, 0.75, 0.3, 0.3]).then_some(v);
            }
            _ => return false,
        }
        true
    }

    pub fn finish(mut self) -> (PageSetup, Option<u32>) {
        if self.fit_to_page {
            // Fitting decides the scale; the stored one only applies when fitting is off.
            self.page.fit = Some(self.fit);
            self.page.scale = None;
        }
        (self.page, self.tab_color)
    }
}

impl PageSetup {
    /// Apply to a worksheet being written.
    pub(crate) fn write(&self, ws: &mut rust_xlsxwriter::Worksheet) {
        if self.landscape {
            ws.set_landscape();
        }
        if let Some(p) = self.paper {
            ws.set_paper_size(p);
        }
        if let Some((w, h)) = self.fit {
            ws.set_print_fit_to_pages(w, h);
        } else if let Some(s) = self.scale {
            ws.set_print_scale(s.clamp(10, 400));
        }
        if let Some([l, r, t, b, h, f]) = self.margins {
            ws.set_margins(l, r, t, b, h, f);
        }
        if self.center_h {
            ws.set_print_center_horizontally(true);
        }
        if self.center_v {
            ws.set_print_center_vertically(true);
        }
        if self.gridlines {
            ws.set_print_gridlines(true);
        }
        if self.headings {
            ws.set_print_headings(true);
        }
        if self.black_and_white {
            ws.set_print_black_and_white(true);
        }
        if self.over_then_down {
            ws.set_page_order(false);
        }
        if let Some(n) = self.first_page {
            ws.set_print_first_page_number(n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(elements: &str) -> (PageSetup, Option<u32>) {
        let mut r = PageReader::default();
        let mut x = quick_xml::Reader::from_str(elements);
        while let Ok(quick_xml::events::Event::Empty(e)) = x.read_event() {
            let name = e.local_name().as_ref().to_string();
            assert!(r.element(&name, &e), "{name}");
        }
        r.finish()
    }

    #[test]
    fn page_setup_values() {
        let (p, tab) = read(
            r#"<pageSetup orientation="landscape" paperSize="9" scale="55" pageOrder="overThenDown" blackAndWhite="1" useFirstPageNumber="1" firstPageNumber="3"/><tabColor rgb="FF00B050"/>"#,
        );
        assert_eq!(
            p,
            PageSetup {
                landscape: true,
                paper: Some(9),
                scale: Some(55),
                black_and_white: true,
                over_then_down: true,
                first_page: Some(3),
                ..PageSetup::default()
            }
        );
        assert_eq!(tab, Some(0x00B050));
        // Excel's defaults are not stored.
        let (p, _) =
            read(r#"<pageSetup orientation="portrait" paperSize="1" scale="100" pageOrder="downThenOver" firstPageNumber="3"/>"#);
        assert_eq!(p, PageSetup::default());
        assert_eq!(read(r#"<pageSetup scale="1000"/>"#).0.scale, Some(400));
    }

    #[test]
    fn margins_other_than_the_default() {
        let m = |attrs: &str| read(&format!("<pageMargins {attrs}/>")).0.margins;
        assert_eq!(m(r#"left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3""#), None);
        assert_eq!(m(""), None);
        assert_eq!(m(r#"left="0.25""#), Some([0.25, 0.7, 0.75, 0.75, 0.3, 0.3]));
        assert_eq!(m(r#"left="0.7000001""#), Some([0.7000001, 0.7, 0.75, 0.75, 0.3, 0.3]));
        // Negative or not a number: the default.
        assert_eq!(m(r#"left="-1" top="NaN" bottom="x""#), None);
    }

    #[test]
    fn fit_to_page_replaces_the_scale() {
        let (p, _) = read(r#"<pageSetUpPr fitToPage="1"/><pageSetup scale="55" fitToHeight="0"/>"#);
        assert_eq!((p.fit, p.scale), (Some((1, 0)), None));
        let (p, _) = read(r#"<pageSetUpPr fitToPage="0"/><pageSetup scale="55" fitToHeight="0"/>"#);
        assert_eq!((p.fit, p.scale), (None, Some(55)));
        let (p, _) = read(r#"<printOptions horizontalCentered="1" verticalCentered="1" gridLines="1" headings="1"/>"#);
        assert!(p.center_h && p.center_v && p.gridlines && p.headings);
        let mut r = PageReader::default();
        let mut x = quick_xml::Reader::from_str("<cols/>");
        let Ok(quick_xml::events::Event::Empty(e)) = x.read_event() else { panic!() };
        assert!(!r.element("cols", &e));
    }
}
