// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/lens/lens_overlay_mime_type.h`: the `lens::MimeType`
//! enum that `contextual_search::FileInfo` stores. The values are the C++ ones.

/// `lens::MimeType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MimeType {
    /// `kUnknown`: the document type is not one of the types below. This is the
    /// default.
    #[default]
    Unknown = 0,
    /// `kPdf`: "application/pdf".
    Pdf = 1,
    /// `kHtml`: "text/html".
    Html = 2,
    /// `kPlainText`: "text/plain".
    PlainText = 3,
    /// `kImage`: "image/*".
    Image = 4,
    /// `kVideo`: "video/*".
    Video = 5,
    /// `kAudio`: "audio/*".
    Audio = 6,
    /// `kJson`: "application/json".
    Json = 7,
    /// `kAnnotatedPageContent`: serialized AnnotatedPageContent proto.
    AnnotatedPageContent = 8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cpp_enum() {
        assert_eq!(MimeType::Unknown as i32, 0);
        assert_eq!(MimeType::Pdf as i32, 1);
        assert_eq!(MimeType::AnnotatedPageContent as i32, 8);
        assert_eq!(MimeType::default(), MimeType::Unknown);
    }
}
