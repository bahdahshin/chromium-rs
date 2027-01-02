// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/selection/page_context.{h,cc}`.
//!
//! The C++ copy constructor and copy assignment are `Clone`: the mojom
//! metadata is cloned deeply, as `StructPtr::Clone()` does.

use chromium_mojom::third_party::blink::public::mojom::content_extraction::ai_page_content_metadata::PageMetadata;
use chromium_proto::components::optimization_guide::proto::features::common_quality_data::AnnotatedPageContent;
use chrome_browser_s27::area_of_interest::AreaOfInterest;
use third_party_api::skia::Bitmap;
use ui_gfx_s1::geometry::Size;
use url_s3::origin::Origin;

/// `selection::PageContext`.
#[derive(Clone, Debug, Default)]
pub struct PageContext {
    pub apc: AnnotatedPageContent,
    /// `blink::mojom::PageMetadataPtr`: `None` is a null pointer.
    pub metadata: Option<PageMetadata>,
    /// `SkBitmap`. The default is a null bitmap.
    pub screenshot: Bitmap,
    /// Optional pre-encoded version of `screenshot` (e.g. redacted JPEG produced
    /// during page context capture) to avoid re-encoding on prompt submission.
    pub encoded_screenshot: Option<EncodedScreenshot>,
    /// Optional PDF document snapshot if the active page is or contains a PDF.
    pub pdf_data: Option<PdfDocumentData>,
}

/// `PageContext::EncodedScreenshot`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EncodedScreenshot {
    pub data: Vec<u8>,
    pub mime_type: String,
    pub size: Size,
}

/// `PageContext::PdfDocumentData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdfDocumentData {
    pub origin: Origin,
    /// Raw PDF bytes; `None` when `size_limit_exceeded` is true.
    pub bytes: Option<Vec<u8>>,
    pub size_limit_exceeded: bool,
}

/// `selection::PageContextWithSelection`.
#[derive(Clone, Debug, Default)]
pub struct PageContextWithSelection {
    pub page_context: PageContext,
    pub area_of_interest: AreaOfInterest,
}

impl PageContextWithSelection {
    /// The constructor that takes both parts.
    pub fn new(page_context: PageContext, area_of_interest: AreaOfInterest) -> Self {
        Self {
            page_context,
            area_of_interest,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s27::area_of_interest::Bounds;
    use chromium_mojom::third_party::blink::public::mojom::content_extraction::ai_page_content_metadata::FrameMetadata;
    use chromium_proto::components::optimization_guide::proto::features::common_quality_data::{
        AnnotatedPageContentVersion, ContentAttributes, ContentNode,
    };
    use third_party_api::skia::ImageInfo;
    use url_parse_s1::{gurl, Url};

    // `SK_ColorBLUE` is 0xFF0000FF. BGRA_8888 stores it as B, G, R, A.
    const SK_COLOR_BLUE_BGRA: [u8; 4] = [0xFF, 0x00, 0x00, 0xFF];

    #[test]
    fn copy_and_assign_copies_all_fields() {
        let mut original = PageContext::default();
        original.apc.version =
            Some(AnnotatedPageContentVersion::ANNOTATED_PAGE_CONTENT_VERSION_1_0);
        original.apc.root_node = Some(ContentNode {
            content_attributes: Some(ContentAttributes {
                common_ancestor_dom_node_id: Some(42),
                ..Default::default()
            }),
            ..Default::default()
        });

        let mut screenshot = Bitmap::new(ImageInfo::n32_premul(4, 3)).expect("4x3 bitmap");
        // `eraseColor(SK_ColorBLUE)` on every pixel.
        for px in screenshot.pixels_mut().chunks_exact_mut(4) {
            px.copy_from_slice(&SK_COLOR_BLUE_BGRA);
        }
        original.screenshot = screenshot;

        original.encoded_screenshot = Some(EncodedScreenshot {
            data: vec![0xFF, 0xD8, 0xFF],
            mime_type: "image/jpeg".to_string(),
            size: Size::new(4, 3),
        });

        original.metadata = Some(PageMetadata {
            frame_metadata: vec![FrameMetadata {
                url: chromium_mojom::url::mojom::url::Url {
                    url: "https://example.com/".to_string(),
                },
                ..Default::default()
            }],
        });

        original.pdf_data = Some(PdfDocumentData {
            origin: Origin::create(&Url::default(), &gurl("https://example.com/")),
            bytes: Some(vec![1, 2, 3]),
            size_limit_exceeded: false,
        });

        let check = |copy: &PageContext| {
            assert_eq!(copy.apc, original.apc);
            assert_eq!(copy.screenshot.width(), 4);
            assert_eq!(copy.screenshot.height(), 3);
            assert_eq!(copy.screenshot.pixel(0, 0), Some(&SK_COLOR_BLUE_BGRA[..]));
            assert_eq!(copy.encoded_screenshot, original.encoded_screenshot);
            let metadata = copy.metadata.as_ref().expect("metadata is set");
            assert_eq!(metadata.frame_metadata.len(), 1);
            assert_eq!(metadata.frame_metadata[0].url.url, "https://example.com/");
            assert_eq!(copy.pdf_data, original.pdf_data);
        };

        let copy = original.clone();
        check(&copy);

        let mut assigned = PageContext::default();
        assigned.clone_from(&original);
        check(&assigned);
    }

    #[test]
    fn with_selection_holds_both_parts() {
        let area = AreaOfInterest {
            bounds: Bounds::default(),
            ..Default::default()
        };
        let with_selection = PageContextWithSelection::new(PageContext::default(), area.clone());
        assert_eq!(with_selection.area_of_interest, area);
        assert_eq!(with_selection.page_context.screenshot, Bitmap::default());
    }
}
