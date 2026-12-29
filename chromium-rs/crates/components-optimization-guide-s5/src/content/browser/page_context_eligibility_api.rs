// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/content/browser/page_context_eligibility_api`.
//!
//! The C++ header declares a C table of function pointers that a shared library
//! exports. The C ABI is not needed in Rust, so the table is a struct of `fn`
//! pointers, and the getter returns a reference to it. The structs keep the C++
//! fields.
//!
//! Differences from the C++:
//! - [`StringViewSpan`] is a slice. Its C++ `data` and `size` are the length
//!   and the pointer of the slice.
//! - The C++ copy and assignment of the structs are the Rust `Clone`.

/// `optimization_guide::MetaTag`: a meta tag, by its name and content attributes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MetaTag {
    pub name: String,
    pub content: String,
}

impl MetaTag {
    /// The C++ `explicit MetaTag(const std::string& name, const std::string& content)`.
    pub fn new(name: &str, content: &str) -> Self {
        Self {
            name: name.to_owned(),
            content: content.to_owned(),
        }
    }
}

/// `optimization_guide::FrameUrl`: a frame URL, by its host and path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameUrl {
    /// The host of the URL of the frame.
    pub host: String,
    /// The path of the URL of the frame.
    pub path: String,
}

impl FrameUrl {
    /// The C++ `explicit FrameUrl(std::string_view host, std::string_view path)`.
    pub fn new(host: &str, path: &str) -> Self {
        Self {
            host: host.to_owned(),
            path: path.to_owned(),
        }
    }
}

/// `optimization_guide::FrameMetadata`: metadata about a frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameMetadata {
    /// The host of the URL of the frame.
    pub host: String,
    /// The path of the URL of the frame.
    pub path: String,
    pub meta_tags: Vec<MetaTag>,
}

impl FrameMetadata {
    /// The C++ `explicit FrameMetadata(host, path, std::vector<MetaTag> meta_tags)`.
    pub fn new(host: &str, path: &str, meta_tags: Vec<MetaTag>) -> Self {
        Self {
            host: host.to_owned(),
            path: path.to_owned(),
            meta_tags,
        }
    }
}

/// `optimization_guide::StringViewSpan`: a span of string views. In Rust it is a
/// slice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StringViewSpan<'a> {
    pub data: &'a [&'a str],
}

/// `optimization_guide::PageEligibility`. The values are the C++ `int32_t`
/// values, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum PageEligibility {
    /// The page is definitively ineligible. Stop processing.
    Ineligible = 0,
    /// The page is fully eligible. No further checks needed.
    Eligible = 1,
    /// Eligibility depends on meta tags. Extract the tags in
    /// `meta_tag_names_affecting_eligibility` and pass them to
    /// `IsPageContextEligible`.
    ConditionalOnMetaTags = 2,
}

/// `optimization_guide::PageEligibilityResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageEligibilityResult<'a> {
    pub status: PageEligibility,
    /// Only meaningful if `status` is `ConditionalOnMetaTags`.
    pub meta_tag_names_affecting_eligibility: StringViewSpan<'a>,
}

/// `optimization_guide::PageContextEligibilityAPI`: the table of functions that
/// the library defines.
#[derive(Clone, Copy)]
pub struct PageContextEligibilityApi {
    /// Whether the page is context eligible.
    pub is_page_context_eligible: fn(&str, &str, &[FrameMetadata]) -> bool,
    /// Whether the page is context eligible with account.
    pub is_page_context_eligible_with_account: fn(&str, &str, &str, &[FrameMetadata]) -> bool,
    /// Whether the page context should be reextracted.
    pub should_reextract_page_context: fn(&str, &str, &[String]) -> bool,
    /// Returns the meta tag names that, if changed on a frame, could affect the
    /// page context eligibility. This could be empty if meta tag changes would
    /// not affect eligibility.
    ///
    /// The returned span points into the library's static data.
    pub get_meta_tag_names_affecting_eligibility:
        fn(&str, &str, &[FrameMetadata]) -> StringViewSpan<'static>,
    /// Checks the page eligibility based on frame URLs before page metadata
    /// extraction. The first entry in `frames` must correspond to the main
    /// frame.
    ///
    /// Caller flow:
    /// 1. Call this method when the set of `frames` or their URLs change.
    /// 2. If the returned `status` is `Ineligible`, the page is definitively
    ///    ineligible; stop processing.
    /// 3. If the returned `status` is `Eligible`, the page is unconditionally
    ///    eligible; no further checks or tag extraction are needed.
    /// 4. If the returned `status` is `ConditionalOnMetaTags`, extract the meta
    ///    tags whose names are in `meta_tag_names_affecting_eligibility` for each
    ///    frame, and pass them to `is_page_context_eligible` (or
    ///    `is_page_context_eligible_with_account`) to evaluate final eligibility
    ///    whenever the tags change.
    pub check_page_eligibility: fn(&[FrameUrl]) -> PageEligibilityResult<'static>,
}

/// `PageContextEligibilityAPIGetter`: the signature of the getter function. The
/// Rust getter returns an `Option`, where the C++ getter returns a pointer.
pub type PageContextEligibilityApiGetter = fn() -> Option<&'static PageContextEligibilityApi>;
