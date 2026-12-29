// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `cups_helper`. The CUPS library is replaced by a fake: a parser for
//! the PPD lines that these tests use, which is a stand-in for `ppdOpenFd`,
//! `ppdFindOption` and the other CUPS calls. The PPD texts are the texts of the
//! C++ tests.

use super::*;
use printing_s2::print_settings::is_color_model_selected;
use std::collections::BTreeMap;

/// One attribute of a PPD: `*Name Spec/Text: "value"`.
struct Attr {
    name: String,
    spec: String,
    value: Option<Vec<u8>>,
}

/// A PPD, as far as these tests need it.
#[derive(Default)]
struct FakePpd {
    options: Vec<(String, PpdOption)>,
    /// The index of the marked choice of each option, by keyword.
    marked: BTreeMap<String, usize>,
    attrs: Vec<Attr>,
    sizes: Vec<PpdSize>,
}

impl PpdFile for FakePpd {
    fn find_attr(&self, name: &str) -> Option<Option<&[u8]>> {
        self.attrs
            .iter()
            .find(|attr| attr.name == name)
            .map(|attr| attr.value.as_deref())
    }

    fn color_device(&self) -> bool {
        matches!(
            self.find_attr("ColorDevice"),
            Some(Some(value)) if value.eq_ignore_ascii_case(b"True")
        )
    }

    fn sizes(&self) -> &[PpdSize] {
        &self.sizes
    }

    fn find_option(&self, keyword: &str) -> Option<&PpdOption> {
        self.options
            .iter()
            .find(|(name, _)| name == keyword)
            .map(|(_, option)| option)
    }

    fn find_marked_choice(&self, keyword: &str) -> Option<&PpdChoice> {
        let option = self.find_option(keyword)?;
        option.choices.get(*self.marked.get(keyword)?)
    }
}

/// The value of a PPD line: the text after the colon, without the quotes.
fn unquote(value: &str) -> Vec<u8> {
    let inner = match value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        Some(inner) => inner,
        None => value,
    };
    inner.as_bytes().to_vec()
}

/// The numbers of the attribute `name` with `spec`, such as `PaperDimension`.
fn attr_numbers(attrs: &[Attr], name: &str, spec: &str) -> Vec<f32> {
    attrs
        .iter()
        .find(|attr| attr.name == name && attr.spec == spec)
        .and_then(|attr| attr.value.as_deref())
        .map(|value| {
            String::from_utf8_lossy(value)
                .split_whitespace()
                .filter_map(|number| number.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// Parses the PPD text. Only the lines of the tests are understood: the open
/// and close of options, defaults, choices, and attributes with an optional
/// spec. `dest` is marked after the defaults, as `cupsMarkOptions` does.
fn parse_ppd(text: &str, dest: &[(Vec<u8>, Vec<u8>)]) -> FakePpd {
    let mut ppd = FakePpd::default();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let Some(body) = line.trim().strip_prefix('*') else {
            continue;
        };
        let (head, rest) = match body.split_once(':') {
            Some((head, rest)) => (head, Some(rest.trim())),
            None => (body, None),
        };
        // A quoted value can go on over several lines, until one ends with a
        // quote.
        let mut value = rest.unwrap_or_default().to_owned();
        if value.starts_with('"') && !(value.len() >= 2 && value.ends_with('"')) {
            for next in lines.by_ref() {
                value.push('\n');
                value.push_str(next.trim());
                if next.trim().ends_with('"') {
                    break;
                }
            }
        }
        let value_bytes = unquote(&value);

        let head = head.trim();
        let (first, remainder) = match head.split_once(char::is_whitespace) {
            Some((first, remainder)) => (first, remainder.trim()),
            None => (head, ""),
        };

        if first == "OpenUI" || first == "JCLOpenUI" {
            // `*OpenUI *Keyword/Text: PickOne`
            let keyword = remainder.trim_start_matches('*');
            let keyword = keyword.split('/').next().unwrap_or_default();
            ppd.options.push((keyword.to_owned(), PpdOption::default()));
        } else if let Some(keyword) = first
            .strip_prefix("Default")
            .filter(|keyword| ppd.find_option(keyword).is_some())
        {
            // `*DefaultKeyword: choice`
            let keyword = keyword.to_owned();
            if let Some((_, option)) = ppd.options.iter_mut().find(|(name, _)| *name == keyword) {
                option.defchoice = value_bytes;
            }
        } else if let Some((_, option)) = ppd.options.iter_mut().find(|(name, _)| name == first) {
            // `*Keyword choice/Text: "..."`
            let choice = remainder.split('/').next().unwrap_or_default();
            let text = remainder.split_once('/').map_or(choice, |(_, text)| text);
            option.choices.push(PpdChoice {
                choice: choice.as_bytes().to_vec(),
                text: text.as_bytes().to_vec(),
            });
        } else {
            // An attribute, `*Name Spec/Text: "value"`, or `*Name: value`.
            let spec = remainder.split('/').next().unwrap_or_default();
            ppd.attrs.push(Attr {
                name: first.to_owned(),
                spec: spec.to_owned(),
                value: rest.map(|_| value_bytes),
            });
        }
    }

    // `ppdMarkDefaults`, then the options of the destination.
    let mut marked = BTreeMap::new();
    for (keyword, option) in &ppd.options {
        if let Some(index) = option
            .choices
            .iter()
            .position(|choice| choice.choice == option.defchoice)
        {
            marked.insert(keyword.clone(), index);
        }
    }
    for (name, value) in dest {
        for (keyword, option) in &ppd.options {
            if keyword.as_bytes() != name.as_slice() {
                continue;
            }
            if let Some(index) = option
                .choices
                .iter()
                .position(|choice| choice.choice == *value)
            {
                marked.insert(keyword.clone(), index);
            }
        }
    }
    ppd.marked = marked;

    // The paper sizes come from the choices of PageSize: the dimensions from
    // PaperDimension, and the printable area from ImageableArea.
    let sizes = match ppd.find_option("PageSize") {
        Some(option) => {
            let marked_index = ppd.marked.get("PageSize").copied();
            option
                .choices
                .iter()
                .enumerate()
                .map(|(index, choice)| {
                    let name = String::from_utf8_lossy(&choice.choice).into_owned();
                    let (width, length) = match attr_numbers(&ppd.attrs, "PaperDimension", &name)[..] {
                        [width, length, ..] => (width, length),
                        _ => (0.0, 0.0),
                    };
                    let (left, bottom, right, top) =
                        match attr_numbers(&ppd.attrs, "ImageableArea", &name)[..] {
                            [left, bottom, right, top, ..] => (left, bottom, right, top),
                            _ => (0.0, 0.0, width, length),
                        };
                    PpdSize {
                        name: choice.choice.clone(),
                        width,
                        length,
                        left,
                        bottom,
                        right,
                        top,
                        marked: marked_index == Some(index),
                    }
                })
                .collect()
        }
        None => Vec::new(),
    };
    ppd.sizes = sizes;
    ppd
}

struct FakeLibrary;

impl PpdLibrary for FakeLibrary {
    fn open(
        &self,
        printer_capabilities: &[u8],
        options: &[(Vec<u8>, Vec<u8>)],
    ) -> Option<Box<dyn PpdFile>> {
        let text = std::str::from_utf8(printer_capabilities).ok()?;
        Some(Box::new(parse_ppd(text, options)))
    }
}

/// A stand-in for the paper sizes of ICU, for the locale "en-US" only: Letter.
/// Other locales give no size, so `get_default_paper_size_from_locale_microns`
/// uses ISO A4, as it does when the lookup fails.
struct FakeLocales;

impl LocalePaperSizes for FakeLocales {
    fn paper_size_millimeters(&self, locale: &str) -> Option<(i32, i32)> {
        if locale == "en-US" {
            Some((279, 216))
        } else {
            None
        }
    }
}

/// `ParsePpdCapabilities`, which must succeed.
fn parse(
    dest: Option<&[(Vec<u8>, Vec<u8>)]>,
    locale: &str,
    text: &str,
) -> PrinterSemanticCapsAndDefaults {
    let mut caps = PrinterSemanticCapsAndDefaults::default();
    assert!(parse_ppd_capabilities(
        &FakeLibrary,
        dest,
        locale,
        text.as_bytes(),
        &FakeLocales,
        &mut caps
    ));
    caps
}

fn parse_text(text: &str) -> PrinterSemanticCapsAndDefaults {
    parse(None, "", text)
}

/// The `UnorderedElementsAre` of the tests.
fn same_elements<T: PartialEq + std::fmt::Debug + Copy>(actual: &[T], expected: &[T]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?} and {expected:?}");
    for item in expected {
        assert!(actual.contains(item), "{item:?} is not in {actual:?}");
    }
}

/// True if the papers have the same name, vendor ID, and size.
fn papers_equal(lhs: &Paper, rhs: &Paper) -> bool {
    lhs.display_name() == rhs.display_name()
        && lhs.vendor_id() == rhs.vendor_id()
        && lhs.size_um() == rhs.size_um()
}

fn verify_capability_color_models(caps: &PrinterSemanticCapsAndDefaults) {
    assert_eq!(is_color_model_selected(caps.color_model), Some(true));
    assert_eq!(is_color_model_selected(caps.bw_model), Some(false));
}

/// The PPD of the resolution tests, with the resolution option `res_name`.
fn generate_ppd_resolution_test_data(res_name: &str) -> String {
    format!(
        "*PPD-Adobe: 4.3\n*OpenUI *{res_name}/{res_name}: PickOne\n*{res_name} 600dpi/600 dpi: \" \"\n*Default{res_name}: 600dpi\n*CloseUI: *{res_name}"
    )
}

#[test]
fn ppd_parsing_no_color_duplex_short_edge() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*OpenGroup: General/General
*OpenUI *ColorModel/Color Model: PickOne
*DefaultColorModel: Gray
*ColorModel Gray/Grayscale: "
  <</cupsColorSpace 0/cupsColorOrder 0>>setpagedevice"
*ColorModel Black/Inverted Grayscale: "
  <</cupsColorSpace 3/cupsColorOrder 0>>setpagedevice"
*CloseUI: *ColorModel
*OpenUI *Duplex/2-Sided Printing: PickOne
*DefaultDuplex: DuplexTumble
*Duplex None/Off: "
  <</Duplex false>>setpagedevice"
*Duplex DuplexNoTumble/LongEdge: "
  </Duplex true/Tumble false>>setpagedevice"
*Duplex DuplexTumble/ShortEdge: "
  <</Duplex true/Tumble true>>setpagedevice"
*CloseUI: *Duplex
*CloseGroup: General"##,
    );
    assert!(caps.collate_capable);
    assert!(caps.collate_default);
    assert_eq!(caps.copies_max, 9999);
    same_elements(
        &caps.duplex_modes,
        &[
            DuplexMode::kSimplex,
            DuplexMode::kLongEdge,
            DuplexMode::kShortEdge,
        ],
    );
    assert_eq!(DuplexMode::kShortEdge, caps.duplex_default);
    assert!(!caps.color_changeable);
    assert!(!caps.color_default);
}

// Test duplex detection code, which regressed in http://crbug.com/103999.
#[test]
fn ppd_parsing_no_color_duplex_simples() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*OpenGroup: General/General
*OpenUI *Duplex/Double-Sided Printing: PickOne
*DefaultDuplex: None
*Duplex None/Off: "
  <</Duplex false>>setpagedevice"
*Duplex DuplexNoTumble/Long Edge (Standard): "
  <</Duplex true/Tumble false>>setpagedevice"
*Duplex DuplexTumble/Short Edge (Flip): "
  <</Duplex true/Tumble true>>setpagedevice"
*CloseUI: *Duplex
*CloseGroup: General"##,
    );
    assert!(caps.collate_capable);
    assert!(caps.collate_default);
    assert_eq!(caps.copies_max, 9999);
    same_elements(
        &caps.duplex_modes,
        &[
            DuplexMode::kSimplex,
            DuplexMode::kLongEdge,
            DuplexMode::kShortEdge,
        ],
    );
    assert_eq!(DuplexMode::kSimplex, caps.duplex_default);
    assert!(!caps.color_changeable);
    assert!(!caps.color_default);
}

#[test]
fn ppd_parsing_no_color_no_duplex() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*OpenGroup: General/General
*OpenUI *ColorModel/Color Model: PickOne
*DefaultColorModel: Gray
*ColorModel Gray/Grayscale: "
  <</cupsColorSpace 0/cupsColorOrder 0>>setpagedevice"
*ColorModel Black/Inverted Grayscale: "
  <</cupsColorSpace 3/cupsColorOrder 0>>setpagedevice"
*CloseUI: *ColorModel
*CloseGroup: General"##,
    );
    assert!(caps.collate_capable);
    assert!(caps.collate_default);
    assert_eq!(caps.copies_max, 9999);
    same_elements(&caps.duplex_modes, &[]);
    assert_eq!(DuplexMode::kUnknownDuplexMode, caps.duplex_default);
    assert!(!caps.color_changeable);
    assert!(!caps.color_default);
}

#[test]
fn ppd_parsing_color_true_duplex_short_edge() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*DefaultColorSpace: CMYK
*OpenGroup: General/General
*OpenUI *ColorModel/Color Model: PickOne
*DefaultColorModel: CMYK
*ColorModel CMYK/Color: "(cmyk) RCsetdevicecolor"
*ColorModel Gray/Black and White: "(gray) RCsetdevicecolor"
*CloseUI: *ColorModel
*OpenUI *Duplex/2-Sided Printing: PickOne
*DefaultDuplex: DuplexTumble
*Duplex None/Off: "
  <</Duplex false>>setpagedevice"
*Duplex DuplexNoTumble/LongEdge: "
  <</Duplex true/Tumble false>>setpagedevice"
*Duplex DuplexTumble/ShortEdge: "
  <</Duplex true/Tumble true>>setpagedevice"
*CloseUI: *Duplex
*CloseGroup: General"##,
    );
    assert!(caps.collate_capable);
    assert!(caps.collate_default);
    assert_eq!(caps.copies_max, 9999);
    same_elements(
        &caps.duplex_modes,
        &[
            DuplexMode::kSimplex,
            DuplexMode::kLongEdge,
            DuplexMode::kShortEdge,
        ],
    );
    assert_eq!(DuplexMode::kShortEdge, caps.duplex_default);
    assert!(caps.color_changeable);
    assert!(caps.color_default);
}

#[test]
fn ppd_parsing_color_false_duplex_long_edge() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*DefaultColorSpace: CMYK
*OpenGroup: General/General
*OpenUI *ColorModel/Color Model: PickOne
*DefaultColorModel: Grayscale
*ColorModel Color/Color: "
  %% FoomaticRIPOptionSetting: ColorModel=Color"
*FoomaticRIPOptionSetting ColorModel=Color: "
  JCLDatamode=Color GSCmdLine=Color"
*ColorModel Grayscale/Grayscale: "
  %% FoomaticRIPOptionSetting: ColorModel=Grayscale"
*FoomaticRIPOptionSetting ColorModel=Grayscale: "
  JCLDatamode=Grayscale GSCmdLine=Grayscale"
*CloseUI: *ColorModel
*OpenUI *Duplex/2-Sided Printing: PickOne
*DefaultDuplex: DuplexNoTumble
*Duplex None/Off: "
  <</Duplex false>>setpagedevice"
*Duplex DuplexNoTumble/LongEdge: "
  <</Duplex true/Tumble false>>setpagedevice"
*Duplex DuplexTumble/ShortEdge: "
  <</Duplex true/Tumble true>>setpagedevice"
*CloseUI: *Duplex
*CloseGroup: General"##,
    );
    assert!(caps.collate_capable);
    assert!(caps.collate_default);
    assert_eq!(caps.copies_max, 9999);
    same_elements(
        &caps.duplex_modes,
        &[
            DuplexMode::kSimplex,
            DuplexMode::kLongEdge,
            DuplexMode::kShortEdge,
        ],
    );
    assert_eq!(DuplexMode::kLongEdge, caps.duplex_default);
    assert!(caps.color_changeable);
    assert!(!caps.color_default);
}

#[test]
fn ppd_parsing_page_size() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*OpenUI *PageSize: PickOne
*DefaultPageSize: Legal
*PageSize Letter/US Letter: "
  <</DeferredMediaSelection true /PageSize [612 792]
  /ImagingBBox null /MediaClass null >> setpagedevice"
*End
*PageSize Legal/US Legal: "
  <</DeferredMediaSelection true /PageSize [612 1008]
  /ImagingBBox null /MediaClass null >> setpagedevice"
*End
*DefaultPaperDimension: Legal
*PaperDimension Letter/US Letter: "612   792"
*PaperDimension Legal/US Legal: "612  1008"
*CloseUI: *PageSize"##,
    );
    assert_eq!(2, caps.papers.len());
    assert_eq!("Letter", caps.papers[0].vendor_id());
    assert_eq!("US Letter", caps.papers[0].display_name());
    assert_eq!(215900, caps.papers[0].size_um().width());
    assert_eq!(279400, caps.papers[0].size_um().height());
    assert_eq!("Legal", caps.papers[1].vendor_id());
    assert_eq!("US Legal", caps.papers[1].display_name());
    assert_eq!(215900, caps.papers[1].size_um().width());
    assert_eq!(355600, caps.papers[1].size_um().height());
    assert!(papers_equal(&caps.papers[1], &caps.default_paper));
}

#[test]
fn ppd_parsing_page_size_no_default_specified() {
    {
        let caps = parse(
            None,
            "en-US",
            r##"*PPD-Adobe: "4.3"
*OpenUI *PageSize: PickOne
*PageSize A3/ISO A3: "
  << /DeferredMediaSelection true /PageSize [842 1191]
  /ImagingBBox null >> setpagedevice"
*End
*PageSize A4/ISO A4: "
  << /DeferredMediaSelection true /PageSize [595 842]
  /ImagingBBox null >> setpagedevice"
*End
*PageSize Legal/US Legal: "
  << /DeferredMediaSelection true /PageSize [612 1008]
  /ImagingBBox null >> setpagedevice"
*End
*PageSize Letter/US Letter: "
  << /DeferredMediaSelection true /PageSize [612 792]
  /ImagingBBox null >> setpagedevice"
*End
*PaperDimension A3/ISO A3: "842 1191"
*PaperDimension A4/ISO A4: "595 842"
*PaperDimension Legal/US Legal: "612 1008"
*PaperDimension Letter/US Letter: "612 792"
*CloseUI: *PageSize"##,
        );
        assert_eq!(4, caps.papers.len());
        assert_eq!("Letter", caps.papers[3].vendor_id());
        assert_eq!("US Letter", caps.papers[3].display_name());
        assert_eq!(215900, caps.papers[3].size_um().width());
        assert_eq!(279400, caps.papers[3].size_um().height());
        assert!(papers_equal(&caps.papers[3], &caps.default_paper));
    }
    {
        let caps = parse(
            None,
            "en-UK",
            r##"*PPD-Adobe: "4.3"
*OpenUI *PageSize: PickOne
*PageSize A3/ISO A3: "
  << /DeferredMediaSelection true /PageSize [842 1191]
  /ImagingBBox null >> setpagedevice"
*End
*PageSize A4/ISO A4: "
  << /DeferredMediaSelection true /PageSize [595 842]
  /ImagingBBox null >> setpagedevice"
*End
*PageSize Legal/US Legal: "
  << /DeferredMediaSelection true /PageSize [612 1008]
  /ImagingBBox null >> setpagedevice"
*End
*PageSize Letter/US Letter: "
  << /DeferredMediaSelection true /PageSize [612 792]
  /ImagingBBox null >> setpagedevice"
*End
*PaperDimension A3/ISO A3: "842 1191"
*PaperDimension A4/ISO A4: "595 842"
*PaperDimension Legal/US Legal: "612 1008"
*PaperDimension Letter/US Letter: "612 792"
*CloseUI: *PageSize"##,
        );
        assert_eq!(4, caps.papers.len());
        assert_eq!("A4", caps.papers[1].vendor_id());
        assert_eq!("ISO A4", caps.papers[1].display_name());
        assert_eq!(209903, caps.papers[1].size_um().width());
        assert_eq!(297039, caps.papers[1].size_um().height());
        assert!(papers_equal(&caps.papers[1], &caps.default_paper));
    }
}

#[test]
fn ppd_parsing_printable_area() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*OpenUI *PageSize: PickOne
*DefaultPageSize: Legal
*PageSize Letter/US Letter: "
  <</DeferredMediaSelection true /PageSize [612 792]
  /ImagingBBox null /MediaClass null >> setpagedevice"
*End
*PageSize Legal/US Legal: "
  <</DeferredMediaSelection true /PageSize [612 1008]
  /ImagingBBox null /MediaClass null >> setpagedevice"
*End
*DefaultPaperDimension: Legal
*PaperDimension Letter/US Letter: "612   792"
*PaperDimension Legal/US Legal: "612  1008"
*CloseUI: *PageSize
*DefaultImageableArea: Legal
*ImageableArea Letter/US Letter:  "24 30 600 710"
*ImageableArea Legal/US Legal:    "12 12 600 996""##,
    );
    assert_eq!(2, caps.papers.len());

    {
        assert_eq!("Letter", caps.papers[0].vendor_id());
        assert_eq!("US Letter", caps.papers[0].display_name());
        assert_eq!(215900, caps.papers[0].size_um().width());
        assert_eq!(279400, caps.papers[0].size_um().height());
        let printable_area_um = caps.papers[0].printable_area_um();
        assert_eq!(8467, printable_area_um.x());
        assert_eq!(10583, printable_area_um.y());
        assert_eq!(203200, printable_area_um.width());
        assert_eq!(239889, printable_area_um.height());
    }
    {
        assert_eq!("Legal", caps.papers[1].vendor_id());
        assert_eq!("US Legal", caps.papers[1].display_name());
        assert_eq!(215900, caps.papers[1].size_um().width());
        assert_eq!(355600, caps.papers[1].size_um().height());
        let printable_area_um = caps.papers[1].printable_area_um();
        assert_eq!(4233, printable_area_um.x());
        assert_eq!(4233, printable_area_um.y());
        assert_eq!(207434, printable_area_um.width());
        assert_eq!(347134, printable_area_um.height());
        assert!(papers_equal(&caps.papers[1], &caps.default_paper));
    }
}

#[test]
fn ppd_parsing_brother_printers() {
    {
        let caps = parse_text(
            r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI *BRPrintQuality/Color/Mono: PickOne
*DefaultBRPrintQuality: Auto
*BRPrintQuality Auto/Auto: ""
*BRPrintQuality Color/Color: ""
*BRPrintQuality Black/Mono: ""
*CloseUI: *BRPrintQuality"##,
        );
        assert!(caps.color_changeable);
        assert!(caps.color_default);
        assert_eq!(ColorModel::kBrotherBRScript3Color, caps.color_model);
        assert_eq!(ColorModel::kBrotherBRScript3Black, caps.bw_model);
        verify_capability_color_models(&caps);
    }
    {
        let caps = parse_text(
            r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI *BRMonoColor/Color / Mono: PickOne
*DefaultBRMonoColor: Auto
*BRMonoColor Auto/Auto: ""
*BRMonoColor FullColor/Color: ""
*BRMonoColor Mono/Mono: ""
*CloseUI: *BRMonoColor"##,
        );
        assert!(caps.color_changeable);
        assert!(caps.color_default);
        assert_eq!(ColorModel::kBrotherCUPSColor, caps.color_model);
        assert_eq!(ColorModel::kBrotherCUPSMono, caps.bw_model);
        verify_capability_color_models(&caps);
    }
    {
        let caps = parse_text(
            r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI *BRDuplex/Two-Sided Printing: PickOne
*DefaultBRDuplex: DuplexTumble
*BRDuplex DuplexTumble/Short-Edge Binding: ""
*BRDuplex DuplexNoTumble/Long-Edge Binding: ""
*BRDuplex None/Off: ""
*CloseUI: *BRDuplex"##,
        );
        same_elements(
            &caps.duplex_modes,
            &[
                DuplexMode::kSimplex,
                DuplexMode::kLongEdge,
                DuplexMode::kShortEdge,
            ],
        );
        assert_eq!(DuplexMode::kShortEdge, caps.duplex_default);
    }
}

#[test]
fn ppd_parsing_hp_printers() {
    {
        let caps = parse_text(
            r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI *HPColorMode/Mode: PickOne
*DefaultHPColorMode: ColorPrint
*HPColorMode ColorPrint/Color: "
  << /ProcessColorModel /DeviceCMYK >> setpagedevice"
*HPColorMode GrayscalePrint/Grayscale: "
  << /ProcessColorModel /DeviceGray >> setpagedevice"
*CloseUI: *HPColorMode"##,
        );
        assert!(caps.color_changeable);
        assert!(caps.color_default);
        assert_eq!(ColorModel::kHPColorColor, caps.color_model);
        assert_eq!(ColorModel::kHPColorBlack, caps.bw_model);
        verify_capability_color_models(&caps);
    }
    {
        let caps = parse_text(
            r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI *HPPJLColorAsGray/Print Color as Gray: PickOne
*DefaultHPPJLColorAsGray: no
*HPPJLColorAsGray yes/On: " "
*HPPJLColorAsGray no/Off: " "
*CloseUI: *HPPJLColorAsGray"##,
        );
        assert!(caps.color_changeable);
        assert!(caps.color_default);
        assert_eq!(ColorModel::kHpPjlColorAsGrayNo, caps.color_model);
        assert_eq!(ColorModel::kHpPjlColorAsGrayYes, caps.bw_model);
        verify_capability_color_models(&caps);
    }
}

#[test]
fn ppd_parsing_canon_printers() {
    {
        let caps = parse_text(
            r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI *CNColorMode/Color Mode: PickOne
*DefaultCNColorMode: color
*CNColorMode mono/Black and White: "<< >>setpagedevice"
*CNColorMode color/Color: "<< >>setpagedevice"
*CloseUI: *CNColorMode"##,
        );
        assert!(caps.color_changeable);
        assert!(caps.color_default);
        assert_eq!(ColorModel::kCanonCNColorModeColor, caps.color_model);
        assert_eq!(ColorModel::kCanonCNColorModeMono, caps.bw_model);
        verify_capability_color_models(&caps);
    }
    {
        let caps = parse_text(
            r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI *CNIJGrayScale/Grayscale Printing: PickOne
*OrderDependency: 0 AnySetup *CNIJGrayScale
*DefaultCNIJGrayScale: 0
*CNIJGrayScale 0/OFF: ""
*CNIJGrayScale 1/ON: ""
*CloseUI: *CNIJGrayScale"##,
        );
        assert!(caps.color_changeable);
        assert!(caps.color_default);
        assert_eq!(ColorModel::kCanonCNIJGrayScaleZero, caps.color_model);
        assert_eq!(ColorModel::kCanonCNIJGrayScaleOne, caps.bw_model);
        verify_capability_color_models(&caps);
    }
}

#[test]
fn ppd_parsing_epson_printers() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI *Ink/Ink: PickOne
*DefaultInk: COLOR
*Ink COLOR/Color: "
  <</cupsBitsPerColor 8 /cupsColorOrder 0
  /cupsColorSpace 1 /cupsCompression 1>> setpagedevice"
*Ink MONO/Monochrome: "
  <</cupsBitsPerColor 8 /cupsColorOrder 0
  /cupsColorSpace 0 /cupsCompression 1>> setpagedevice"
*CloseUI: *Ink"##,
    );
    assert!(caps.color_changeable);
    assert!(caps.color_default);
    assert_eq!(ColorModel::kEpsonInkColor, caps.color_model);
    assert_eq!(ColorModel::kEpsonInkMono, caps.bw_model);
    verify_capability_color_models(&caps);
}

#[test]
fn ppd_parsing_konica_minolta_printers() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI  *SelectColor/Select Color: PickOne
*OrderDependency: 10 AnySetup *SelectColor
*DefaultSelectColor: Color
*SelectColor Color/Color:  "
  <</ProcessColorModel /DeviceCMYK>> setpagedevice"
*SelectColor Grayscale/Grayscale:  "
  <</ProcessColorModel /DeviceGray>> setpagedevice"
*CloseUI: *SelectColor"##,
    );
    assert!(caps.color_changeable);
    assert!(caps.color_default);
    assert_eq!(ColorModel::kColor, caps.color_model);
    assert_eq!(ColorModel::kGrayscale, caps.bw_model);
    verify_capability_color_models(&caps);
}

#[test]
fn ppd_parsing_lexmark_printers() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI *BLW/Black & White: PickOne
*OrderDependency: 13.0 AnySetup *BLW
*DefaultBLW: PrinterS
*BLW PrinterS/Printer Setting: ""
*BLW FalseM/Off: "<< /ProcessColorModel /DeviceCMYK >> setpagedevice"
*BLW TrueM/On: "<< /ProcessColorModel /DeviceGray >> setpagedevice"
*?BLW: "
  gsave
  currentpagedevice /ProcessColorModel get /DeviceGray
  (True) eq {(TrueM)}{(FalseM)} ifelse
  = flush
  grestore
*End
*CloseUI: *BLW"##,
    );
    assert!(caps.color_changeable);
    assert!(!caps.color_default);
    assert_eq!(ColorModel::kColor, caps.color_model);
    assert_eq!(ColorModel::kGray, caps.bw_model);
    verify_capability_color_models(&caps);
}

#[test]
fn ppd_parsing_oki_printers() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI *OKControl/Color Mode: PickOne
*OrderDependency: 105.0 DocumentSetup *OKControl
*DefaultOKControl: Auto
*OKControl Auto/Automatic: "
 globaldict /OK@ColorMono 2 copy known{pop pop}{0 put}ifelse
 /DriverOps /ProcSet 2 copy resourcestatus{
  pop pop findresource
  globaldict /OK@ColorMono get 1 eq{
   5 4 false <</SelectHalftone 1>> true 6 -1 roll }{
   dup dup
   currentpagedevice /UseCIEColor 2 copy known{get not{
   dup dup
   1 exch /setdri_cm get exec 0 exch /setcrd get exec
   }if}{pop pop}ifelse
   <</CMYKTransform 1>> exch /setdrinfo get exec
   0 exch /setdri_bk get exec
   1 0 false <</SelectColorMode 0 /SelectHalftone 1>> false 6 -1 roll
  }ifelse
  /setcolmode 2 copy known{get exec}{7{pop}repeat}ifelse
 }{pop pop}ifelse"
*End
*OKControl Gray/Gray Scale Print: "
 /DriverOps /ProcSet 2 copy resourcestatus{
  pop pop findresource
  5 4 false <</SelectHalftone 1>> true 6 -1 roll
  /setcolmode 2 copy known{get exec}{7{pop}repeat}ifelse
 }{pop pop}ifelse
 /DriverOps /ProcSet 2 copy resourcestatus{
 pop pop findresource dup 1 exch /setprtspeed get exec
 /unloadscreenobo get exec
 userdict /setcolorspace 2 copy known {undef}{pop pop}ifelse
 }{pop pop}ifelse"
*End
*CloseUI: *OKControl"##,
    );
    assert!(caps.color_changeable);
    assert!(caps.color_default);
    assert_eq!(ColorModel::kOkiOKControlColor, caps.color_model);
    assert_eq!(ColorModel::kOkiOKControlGray, caps.bw_model);
    verify_capability_color_models(&caps);
}

#[test]
fn ppd_parsing_samsung_printers() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI *ColorMode/Color Mode:  Boolean
*DefaultColorMode: True
*ColorMode False/Grayscale: ""
*ColorMode True/Color: ""
*CloseUI: *ColorMode"##,
    );
    assert!(caps.color_changeable);
    assert!(caps.color_default);
    assert_eq!(ColorModel::kColorModeColor, caps.color_model);
    assert_eq!(ColorModel::kColorModeMonochrome, caps.bw_model);
    verify_capability_color_models(&caps);
}

#[test]
fn ppd_parsing_sharp_printers() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI *ARCMode/Color Mode: PickOne
*OrderDependency: 180 AnySetup *ARCMode
*DefaultARCMode: CMAuto
*ARCMode CMAuto/Automatic: ""
*End
*ARCMode CMColor/Color: ""
*End
*ARCMode CMBW/Black and White: ""
*End
*CloseUI: *ARCMode"##,
    );
    assert!(caps.color_changeable);
    assert!(caps.color_default);
    assert_eq!(ColorModel::kSharpARCModeCMColor, caps.color_model);
    assert_eq!(ColorModel::kSharpARCModeCMBW, caps.bw_model);
    verify_capability_color_models(&caps);
}

#[test]
fn ppd_parsing_xerox_printers() {
    {
        let caps = parse_text(
            r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI *XRXColor/Color Correction: PickOne
*OrderDependency: 48.0 AnySetup *XRXColor
*DefaultXRXColor: Automatic
*XRXColor Automatic/Automatic: "
  <</ProcessColorModel /DeviceCMYK>> setpagedevice"
*XRXColor BW/Black and White:  "
  <</ProcessColorModel /DeviceGray>> setpagedevice"
*CloseUI: *XRXColor"##,
        );
        assert!(caps.color_changeable);
        assert!(caps.color_default);
        assert_eq!(ColorModel::kXeroxXRXColorAutomatic, caps.color_model);
        assert_eq!(ColorModel::kXeroxXRXColorBW, caps.bw_model);
        verify_capability_color_models(&caps);
    }
    {
        let caps = parse_text(
            r##"*PPD-Adobe: "4.3"
*ColorDevice: True
*OpenUI *XROutputColor/Xerox Black and White: PickOne
*OrderDependency: 10 AnySetup *XROutputColor
*DefaultXROutputColor: PrintAsColor
*XROutputColor Unspecified/Printer Default: ""
*XROutputColor PrintAsColor/Off (Use Document Color): ""
*XROutputColor PrintAsGrayscale/On: "
  <</ProcessColorModel /DeviceGray >> setpagedevice "
*CloseUI: *XROutputColor"##,
        );
        assert!(caps.color_changeable);
        assert!(caps.color_default);
        assert_eq!(
            ColorModel::kXeroxXROutputColorPrintAsColor,
            caps.color_model
        );
        assert_eq!(
            ColorModel::kXeroxXROutputColorPrintAsGrayscale,
            caps.bw_model
        );
        verify_capability_color_models(&caps);
    }
}

#[test]
fn ppd_parsing_cups_max_copies() {
    {
        let caps = parse_text(
            r##"*PPD-Adobe: "4.3"
*cupsMaxCopies: 99
*OpenUI *ColorMode/Color Mode:  Boolean
*DefaultColorMode: True
*CloseUI: *ColorMode"##,
        );
        assert_eq!(99, caps.copies_max);
    }
    {
        let caps = parse_text(
            r##"*PPD-Adobe: "4.3"
*cupsMaxCopies: notavalidnumber
*OpenUI *ColorMode/Color Mode:  Boolean
*DefaultColorMode: True
*CloseUI: *ColorMode"##,
        );
        assert_eq!(9999, caps.copies_max);
    }
}

#[test]
fn ppd_parsing_resolution_tag_names() {
    let test_res_names = [
        "Resolution",
        "JCLResolution",
        "SetResolution",
        "CNRes_PGP",
        "HPPrintQuality",
        "LXResolution",
        "BRResolution",
    ];
    let expected_resolutions = [Size::new(600, 600)];
    for res_name in test_res_names {
        let caps = parse(None, "", &generate_ppd_resolution_test_data(res_name));
        assert_eq!(expected_resolutions.as_slice(), caps.dpis.as_slice());
        assert_eq!(expected_resolutions[0], caps.default_dpi);
    }
}

#[test]
fn ppd_parsing_resolution_invalid_default_resolution() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*OpenUI *Resolution/Resolution: PickOne
*DefaultResolution: 500dpi
*Resolution 600dpi/600 dpi: ""
*CloseUI: *Resolution"##,
    );
    assert_eq!(vec![Size::new(600, 600)], caps.dpis);
    assert!(caps.default_dpi.is_empty());
}

#[test]
fn ppd_parsing_resolution_standalone_default_resolution() {
    // The PPD spec allows for standalone default keywords, which implies there is
    // only 1 resolution and it is the default.
    let expected_resolution = Size::new(500, 500);
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*OpenUI *ColorModel/Color Model: PickOne
*DefaultColorModel: CMYK
*ColorModel CMYK/Color: "(cmyk) RCsetdevicecolor"
*ColorModel Gray/Black and White: "(gray) RCsetdevicecolor"
*CloseUI: *ColorModel
*DefaultResolution: 500dpi
*OpenUI *Duplex/2-Sided Printing: PickOne
*DefaultDuplex: DuplexTumble
*Duplex None/Off: <</Duplex false>>setpagedevice"
*Duplex DuplexNoTumble/LongEdge: <</Duplex true/Tumble false>>setpagedevice"
*CloseUI: *Duplex"##,
    );
    assert_eq!(vec![expected_resolution], caps.dpis);
    assert_eq!(expected_resolution, caps.default_dpi);
}

#[test]
fn ppd_parsing_resolution_no_resolution() {
    let expected_dpi = Size::new(K_DEFAULT_PDF_DPI, K_DEFAULT_PDF_DPI);
    // If the PPD does not have a valid resolution, the DPI should still be set to
    // an OS-dependent default value.
    {
        let caps = parse_text(
            r##"*PPD-Adobe: "4.3"
*OpenUI *Resolution/Resolution: PickOne
*CloseUI: *Resolution"##,
        );
        assert_eq!(vec![expected_dpi], caps.dpis);
        assert_eq!(expected_dpi, caps.default_dpi);
    }
    // Same goes for a PPD that is missing the resolution option entirely.
    {
        let caps = parse_text(r##"*PPD-Adobe: "4.3""##);
        assert_eq!(vec![expected_dpi], caps.dpis);
        assert_eq!(expected_dpi, caps.default_dpi);
    }
    // Same goes for a PPD where the resolution option only contains a
    // DefaultResolution but no actual Resolution values.
    {
        let caps = parse_text(
            r##"*PPD-Adobe: "4.3"
*OpenUI *Resolution/Resolution: PickOne
*DefaultResolution: 500dpi
*CloseUI: *Resolution"##,
        );
        assert_eq!(vec![expected_dpi], caps.dpis);
        assert_eq!(expected_dpi, caps.default_dpi);
    }
}

#[test]
fn ppd_parsing_resolution_no_default_resolution() {
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*OpenUI *Resolution/Resolution: PickOne
*Resolution 600dpi/600 dpi: ""
*CloseUI: *Resolution"##,
    );
    assert_eq!(vec![Size::new(600, 600)], caps.dpis);
    assert!(caps.default_dpi.is_empty());
}

#[test]
fn ppd_parsing_resolution_dpi_format() {
    let expected_resolutions = [
        Size::new(500, 500),
        Size::new(600, 600),
        Size::new(2400, 600),
    ];
    let caps = parse_text(
        r##"*PPD-Adobe: "4.3"
*JCLOpenUI *Resolution/Resolution: PickOne
*OrderDependency: 100 JCLSetup *Resolution
*DefaultResolution: 600dpi
*Resolution 500x500dpi/500 dpi: " "
*Resolution 0.5dpi/0.5 dpi: " "
*Resolution 5.0dpi/5 dpi: " "
*Resolution 600dpi/600 dpi: " "
*Resolution 0dpi/0 dpi: " "
*Resolution 1e1dpi/10 dpi: " "
*Resolution -3dpi/-3 dpi: " "
*Resolution -3x300dpi/dpi: " "
*Resolution 300x0dpi/dpi: " "
*Resolution 50/50: " "
*Resolution 50dpis/50 dpis: " "
*Resolution 30x30dpis/30 dpis: " "
*Resolution 2400x600dpi/HQ1200: " "
*JCLCloseUI: *Resolution"##,
    );
    assert_eq!(expected_resolutions.as_slice(), caps.dpis.as_slice());
    assert_eq!(expected_resolutions[1], caps.default_dpi);
}

#[test]
fn ppd_sets_dest_options() {
    // Set long edge duplex mode in the destination options even though the PPD
    // sets short edge duplex mode as the default.
    let dest = vec![(b"Duplex".to_vec(), b"DuplexNoTumble".to_vec())];
    let caps = parse(
        Some(&dest),
        "",
        r##"*PPD-Adobe: "4.3"
*OpenUI *Duplex/2-Sided Printing: PickOne
*DefaultDuplex: DuplexTumble
*Duplex None/Off: "
  <</Duplex false>>setpagedevice"
*Duplex DuplexNoTumble/LongEdge: "
  </Duplex true/Tumble false>>setpagedevice"
*Duplex DuplexTumble/ShortEdge: "
  <</Duplex true/Tumble true>>setpagedevice"
*CloseUI: *Duplex"##,
    );
    same_elements(
        &caps.duplex_modes,
        &[
            DuplexMode::kSimplex,
            DuplexMode::kLongEdge,
            DuplexMode::kShortEdge,
        ],
    );
    assert_eq!(DuplexMode::kLongEdge, caps.duplex_default);
}

// The test "NoTempFileLeftBehind" of the C++ is not ported: it checks that
// ParsePpdCapabilities leaves no file in the temporary directory. This port
// does not create that file; the caller writes the PPD and deletes it.
