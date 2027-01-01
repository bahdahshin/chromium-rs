// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/document_metadata.{h,cc}`.

use chromium_base::time::Time;

/// The PDF version of a document.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PdfVersion {
    #[default]
    Unknown = 0,
    k1_0 = 1,
    k1_1 = 2,
    k1_2 = 3,
    k1_3 = 4,
    k1_4 = 5,
    k1_5 = 6,
    k1_6 = 7,
    k1_7 = 8,
    /// Not an actual version. Kept for metrics purposes.
    k1_8 = 9,
    k2_0 = 10,
}

/// The largest value of [`PdfVersion`] (`kMaxValue`).
pub const PDF_VERSION_MAX_VALUE: PdfVersion = PdfVersion::k2_0;

/// The type of form that a document contains.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FormType {
    #[default]
    None = 0,
    AcroForm = 1,
    XfaFull = 2,
    XfaForeground = 3,
}

/// The largest value of [`FormType`] (`kMaxValue`).
pub const FORM_TYPE_MAX_VALUE: FormType = FormType::XfaForeground;

/// A document's language tag, kept as its BCP 47 text only. This is not a port
/// of `base::i18n::LanguageTag`: that class needs the BCP 47 parser of
/// `base/i18n/internal` (about 2,000 lines) and the subtag and extension
/// helpers, and no crate has them. The tag is not validated here.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LanguageTag(String);

impl LanguageTag {
    /// Wraps the BCP 47 text of a tag.
    pub fn new(tag: &str) -> Self {
        Self(tag.to_string())
    }

    /// The BCP 47 text of the tag.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Metadata of a PDF document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DocumentMetadata {
    /// Version of the document.
    pub version: PdfVersion,
    /// The size of the document in bytes.
    pub size_bytes: usize,
    /// Number of pages in the document.
    pub page_count: usize,
    /// Whether the document is optimized by linearization (see annex F "Linearized
    /// PDF" of the ISO 32000-1:2008 spec).
    pub linearized: bool,
    /// Whether the document contains file attachments (see section 12.5.6.15 "File
    /// Attachment Annotations" of the ISO 32000-1:2008 spec).
    pub has_attachments: bool,
    /// The type of form contained in the document.
    pub form_type: FormType,
    /// The document's title.
    pub title: String,
    /// The name of the document's creator.
    pub author: String,
    /// The document's subject.
    pub subject: String,
    /// The document's keywords.
    pub keywords: String,
    /// The name of the application that created the original document.
    pub creator: String,
    /// If the document's format was not originally PDF, the name of the
    /// application that converted the document to PDF.
    pub producer: String,
    /// The date and time the document was created.
    pub creation_date: Time,
    /// The date and time the document was most recently modified.
    pub mod_date: Time,
    /// The document's language tag.
    pub language_tag: Option<LanguageTag>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_metadata_is_empty() {
        let metadata = DocumentMetadata::default();
        assert_eq!(metadata.version, PdfVersion::Unknown);
        assert_eq!(metadata.size_bytes, 0);
        assert_eq!(metadata.page_count, 0);
        assert!(!metadata.linearized);
        assert!(!metadata.has_attachments);
        assert_eq!(metadata.form_type, FormType::None);
        assert!(metadata.title.is_empty());
        assert!(metadata.language_tag.is_none());
    }

    #[test]
    fn max_values_are_the_last_enumerators() {
        assert_eq!(PDF_VERSION_MAX_VALUE, PdfVersion::k2_0);
        assert!(PdfVersion::k1_8 < PDF_VERSION_MAX_VALUE);
        assert_eq!(FORM_TYPE_MAX_VALUE, FormType::XfaForeground);
    }

    #[test]
    fn language_tag_keeps_its_text() {
        let tag = LanguageTag::new("en-US");
        assert_eq!(tag.as_str(), "en-US");
    }
}
