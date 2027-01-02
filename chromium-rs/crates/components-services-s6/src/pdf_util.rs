// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/pdf/common/pdf_util.{h,cc}`.

use chromium_base::metrics::Histograms;
use extensions_common_s1::constants::{extension_misc, EXTENSION_SCHEME};
use third_party_api::skia::{color_set_rgb, Color};
use url_s3::origin::Origin;

/// Whether the build includes extensions (`BUILDFLAG(ENABLE_EXTENSIONS)`).
/// The Linux and ChromeOS builds ported here have extensions enabled.
pub const ENABLE_EXTENSIONS: bool = true;

/// `PDFLoadStatus`. The discriminants are the values that the histogram
/// records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum PdfLoadStatus {
    LoadedFullPagePdfWithPdfium = 0,
    LoadedEmbeddedPdfWithPdfium = 1,
    ShowedDisabledPluginPlaceholderForEmbeddedPdf = 2,
    TriggeredNoGestureDriveByDownload = 3,
    LoadedIframePdfWithNoPdfViewer = 4,
    ViewPdfClickedInPdfPluginPlaceholder = 5,
    /// `kPdfLoadStatusCount`: the number of entries, used as the histogram
    /// maximum.
    PdfLoadStatusCount = 6,
}

/// The name of the histogram that `report_pdf_load_status` records to.
pub const PDF_LOAD_STATUS_HISTOGRAM: &str = "PDF.LoadStatus2";

/// `ReportPDFLoadStatus`: records `status` in the `PDF.LoadStatus2` histogram
/// of `histograms`.
pub fn report_pdf_load_status(histograms: &Histograms, status: PdfLoadStatus) {
    histograms.record(PDF_LOAD_STATUS_HISTOGRAM, status as i64);
}

/// `IsPdfExtensionOrigin`: true for the origin of the built-in PDF viewer
/// extension.
pub fn is_pdf_extension_origin(origin: &Origin) -> bool {
    if !ENABLE_EXTENSIONS {
        return false;
    }
    origin.scheme() == EXTENSION_SCHEME.as_bytes()
        && origin.host() == extension_misc::PDF_EXTENSION_ID.as_bytes()
}

/// `IsPdfInternalPluginAllowedOrigin`: the PDF viewer extension, or one of the
/// additional allowed origins.
pub fn is_pdf_internal_plugin_allowed_origin(
    origin: &Origin,
    additional_allowed_origins: &[Origin],
) -> bool {
    is_pdf_extension_origin(origin) || additional_allowed_origins.contains(origin)
}

/// The colour of the PDF extension background, `SkColorSetRGB(40, 40, 40)`.
pub fn get_pdf_background_color() -> Color {
    color_set_rgb(40, 40, 40)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin_of(url: &str) -> Origin {
        let gurl = url_parse_s1::gurl(url);
        Origin::create(&url_parse_s1::Url::default(), &gurl)
    }

    #[test]
    fn is_pdf_extension_origin_test() {
        // Extension URLs need the chrome-extension scheme to be a standard scheme.
        let _registry = url_s2::url_util::ScopedSchemeRegistryForTests::new();
        assert!(url_s2::url_util::add_standard_scheme(
            "chrome-extension",
            url_4::scheme_registry::SchemeType::WithHost
        )
        .is_ok());
        assert!(!is_pdf_extension_origin(&origin_of("https://example.com/")));
        assert!(!is_pdf_extension_origin(&origin_of(
            "https://mhjfbmdgcfjbbpaeojofohoefgiehjai/"
        )));
        assert!(!is_pdf_extension_origin(&origin_of(
            "chrome-extension://foo/"
        )));
        assert_eq!(
            is_pdf_extension_origin(&origin_of(
                "chrome-extension://mhjfbmdgcfjbbpaeojofohoefgiehjai/"
            )),
            ENABLE_EXTENSIONS
        );
    }

    #[test]
    fn report_pdf_load_status_records_sample() {
        let histograms = Histograms::default();
        report_pdf_load_status(&histograms, PdfLoadStatus::LoadedEmbeddedPdfWithPdfium);
        report_pdf_load_status(
            &histograms,
            PdfLoadStatus::ViewPdfClickedInPdfPluginPlaceholder,
        );
        assert_eq!(histograms.samples(PDF_LOAD_STATUS_HISTOGRAM), vec![1, 5]);
        assert_eq!(PdfLoadStatus::PdfLoadStatusCount as i64, 6);
    }

    #[test]
    fn is_pdf_internal_plugin_allowed_origin_test() {
        let extra = [origin_of("https://allowed.example/")];
        assert!(is_pdf_internal_plugin_allowed_origin(
            &origin_of("https://allowed.example/"),
            &extra
        ));
        assert!(!is_pdf_internal_plugin_allowed_origin(
            &origin_of("https://other.example/"),
            &extra
        ));
        assert!(!is_pdf_internal_plugin_allowed_origin(
            &origin_of("https://other.example/"),
            &[]
        ));
    }

    #[test]
    fn get_pdf_background_color_test() {
        assert_eq!(get_pdf_background_color(), color_set_rgb(40, 40, 40));
    }
}
