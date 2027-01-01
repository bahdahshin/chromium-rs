// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ttc/app/public/page_context_types.h` and `.cc`.

use std::fmt;

use chromium_proto::components::optimization_guide::proto::features::common_quality_data::AnnotatedPageContent;
use chromium_proto::wire::Message;
use url_s2::gurl::GURL;

/// `ttc::PageRestrictionReason`: why page context was withheld for the active
/// tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageRestrictionReason {
    #[default]
    Other,
    UnsupportedScheme,
    EnterprisePolicy,
    SafetyPolicy,
    RendererUnavailable,
}

impl fmt::Display for PageRestrictionReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            PageRestrictionReason::Other => "Other",
            PageRestrictionReason::UnsupportedScheme => "UnsupportedScheme",
            PageRestrictionReason::EnterprisePolicy => "EnterprisePolicy",
            PageRestrictionReason::SafetyPolicy => "SafetyPolicy",
            PageRestrictionReason::RendererUnavailable => "RendererUnavailable",
        };
        f.write_str(name)
    }
}

/// `ttc::TabContextInfo`: the URL, title and MIME type of a tab's page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabContextInfo {
    /// The URL of the tab's page.
    pub url: GURL,
    /// The title of the tab's page.
    pub title: String,
    /// The MIME type of the tab's document, e.g. "text/html". Empty if unknown.
    pub mime_type: String,
}

impl TabContextInfo {
    /// `TabContextInfo(GURL, std::string, std::string)`.
    pub fn new(url: GURL, title: String, mime_type: String) -> Self {
        Self {
            url,
            title,
            mime_type,
        }
    }
}

impl fmt::Display for TabContextInfo {
    /// `operator<<(std::ostream&, const TabContextInfo&)`. The URL is shown as
    /// it is stored, and bytes that are not UTF-8 are replaced only in this
    /// text for logs.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{url: \"{}\", title: \"{}\", mime_type: \"{}\"}}",
            String::from_utf8_lossy(self.url.possibly_invalid_spec()),
            self.title,
            self.mime_type
        )
    }
}

/// `ttc::SharedPageContext`: a tab and the annotated content of its page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SharedPageContext {
    pub tab: TabContextInfo,
    /// Empty when the content is not available (e.g. PDFs, transient failures).
    pub apc: AnnotatedPageContent,
}

impl SharedPageContext {
    /// `SharedPageContext(TabContextInfo, AnnotatedPageContent)`.
    pub fn new(tab: TabContextInfo, apc: AnnotatedPageContent) -> Self {
        Self { tab, apc }
    }
}

impl fmt::Display for SharedPageContext {
    /// `operator<<(std::ostream&, const SharedPageContext&)`: shows the size of
    /// the serialized content, as `ByteSizeLong()`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{tab: {}, apc_bytes: {}}}",
            self.tab,
            self.apc.encode().len()
        )
    }
}

/// `ttc::RestrictedPageContext`: the reason why the page context is restricted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RestrictedPageContext {
    pub reason: PageRestrictionReason,
}

impl fmt::Display for RestrictedPageContext {
    /// `operator<<(std::ostream&, const RestrictedPageContext&)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{restriction_reason: {}}}", self.reason)
    }
}

/// `ttc::ClearedPageContext`: an update that holds no page context.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClearedPageContext;

impl fmt::Display for ClearedPageContext {
    /// `operator<<(std::ostream&, const ClearedPageContext&)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("{cleared}")
    }
}

/// `ttc::PageContextUpdate`.
#[derive(Clone, Debug, PartialEq)]
pub enum PageContextUpdate {
    Shared(Box<SharedPageContext>),
    Restricted(RestrictedPageContext),
    Cleared(ClearedPageContext),
}
