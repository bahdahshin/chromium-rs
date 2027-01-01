// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdf_accessibility_data_handler.h`: the interface that receives
//! the accessibility data of a PDF. There is no `.cc` for this header in the
//! slice, so the port is the trait [`PdfAccessibilityDataHandler`].
//!
//! The C++ structures `AccessibilityViewportInfo`, `AccessibilityDocInfo`,
//! `AccessibilityPageInfo`, `AccessibilityTextRunInfo`,
//! `AccessibilityCharInfo` and `AccessibilityPageObjects` are declared in
//! headers that no crate has. The trait takes them as associated types.

/// `PdfAccessibilityDataHandler`: receives the accessibility data of a PDF.
pub trait PdfAccessibilityDataHandler {
    /// `AccessibilityViewportInfo`.
    type ViewportInfo;
    /// `AccessibilityDocInfo`.
    type DocInfo;
    /// `AccessibilityPageInfo`.
    type PageInfo;
    /// `AccessibilityTextRunInfo`.
    type TextRunInfo;
    /// `AccessibilityCharInfo`.
    type CharInfo;
    /// `AccessibilityPageObjects`.
    type PageObjects;

    /// `SetAccessibilityViewportInfo(viewport_info)`.
    fn set_accessibility_viewport_info(&mut self, viewport_info: Self::ViewportInfo);

    /// `SetAccessibilityDocInfo(doc_info)`. The document information is
    /// always present, so it is a box and not an option.
    fn set_accessibility_doc_info(&mut self, doc_info: Box<Self::DocInfo>);

    /// `SetAccessibilityPageInfo(page_info, text_runs, chars, page_objects)`.
    fn set_accessibility_page_info(
        &mut self,
        page_info: Self::PageInfo,
        text_runs: Vec<Self::TextRunInfo>,
        chars: Vec<Self::CharInfo>,
        page_objects: Self::PageObjects,
    );

    /// `OnHasSearchifyText()`: at least one page is searchified. The C++
    /// declaration is under `BUILDFLAG(ENABLE_SCREEN_AI_SERVICE)`. The value of
    /// that build flag is not in the tree, so the method is part of the trait.
    /// The C++ says that this function is called at most once.
    fn on_has_searchify_text(&mut self);
}
