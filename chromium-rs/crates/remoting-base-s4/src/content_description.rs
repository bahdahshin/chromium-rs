// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/content_description.h` and
//! `remoting/signaling/content_description.cc`.
//!
//! The XML converter of `components-sync-s6` takes a `ContentDescription` as
//! the trait of that crate. This type implements the trait, and is the class
//! of the C++ header.

use components_sync_s6::signaling::jingle_data_structures::{
    ContentDescription as ContentDescriptionTrait, JingleAuthentication,
};

/// The name of the content of a Chromoting session.
pub const CHROMOTING_CONTENT_NAME: &str = "chromoting";

/// The content description of a session. It holds the authentication of the
/// `<description>` element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentDescription {
    authentication: JingleAuthentication,
}

impl ContentDescription {
    /// Creates a description with `authentication`.
    pub fn new(authentication: JingleAuthentication) -> Self {
        Self { authentication }
    }
}

impl ContentDescriptionTrait for ContentDescription {
    /// `ContentDescription::Clone()`: a new, independent copy.
    fn clone_description(&self) -> Box<dyn ContentDescriptionTrait> {
        Box::new(self.clone())
    }

    /// `ContentDescription::authentication()`.
    fn authentication(&self) -> &JingleAuthentication {
        &self.authentication
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_sync_s6::signaling::jingle_message_xml_converter::{
        content_description_from_xml, content_description_to_xml,
    };

    #[test]
    fn format_and_parse() {
        let description = ContentDescription::new(JingleAuthentication::default());
        let xml = content_description_to_xml(&description);
        let parsed = content_description_from_xml(&xml);
        assert!(parsed.is_some());
    }
}
