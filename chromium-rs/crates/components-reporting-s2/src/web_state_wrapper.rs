// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_content_annotations/core/web_state_wrapper.h` and
//! `.cc`.

use chromium_base::time::Time;
use url_s2::gurl::GURL;

/// `page_content_annotations::PageContentVisibility`: whether the tab or
/// web contents is visible to the user, including partially.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PageContentVisibility {
    /// `kVisible`.
    Visible,
    /// `kHidden`.
    Hidden,
}

/// `page_content_annotations::WebStateWrapper`: a wrapper around WebContents
/// and WebState to be usable by all platforms. The fields are read only, as
/// the `const` members of the C++ struct.
#[derive(Debug)]
pub struct WebStateWrapper {
    is_off_the_record: bool,
    last_committed_url: GURL,
    navigation_timestamp: Time,
    visibility: PageContentVisibility,
}

impl WebStateWrapper {
    /// Creates a wrapper from its parts.
    pub fn new(
        is_off_the_record: bool,
        last_committed_url: GURL,
        navigation_timestamp: Time,
        visibility: PageContentVisibility,
    ) -> Self {
        Self {
            is_off_the_record,
            last_committed_url,
            navigation_timestamp,
            visibility,
        }
    }

    /// Whether the web state is off the record.
    pub fn is_off_the_record(&self) -> bool {
        self.is_off_the_record
    }

    /// The last committed URL.
    pub fn last_committed_url(&self) -> &GURL {
        &self.last_committed_url
    }

    /// The time of the navigation.
    pub fn navigation_timestamp(&self) -> Time {
        self.navigation_timestamp
    }

    /// Whether the web state is visible.
    pub fn visibility(&self) -> PageContentVisibility {
        self.visibility
    }
}
