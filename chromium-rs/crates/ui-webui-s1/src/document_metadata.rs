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
///
/// `L` is the type of [`DocumentMetadata::language_tag`], which is
/// `base::i18n::LanguageTag` in C++. The default, [`LanguageTag`], keeps the
/// text of the tag only. A caller that has the real class passes it as `L`.
#[derive(Clone, Debug, PartialEq)]
pub struct DocumentMetadata<L = LanguageTag> {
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
    pub language_tag: Option<L>,
}

impl<L> Default for DocumentMetadata<L> {
    /// `DocumentMetadata::DocumentMetadata()`: every field has its default value.
    fn default() -> Self {
        Self {
            version: PdfVersion::default(),
            size_bytes: 0,
            page_count: 0,
            linearized: false,
            has_attachments: false,
            form_type: FormType::default(),
            title: String::new(),
            author: String::new(),
            subject: String::new(),
            keywords: String::new(),
            creator: String::new(),
            producer: String::new(),
            creation_date: Time::default(),
            mod_date: Time::default(),
            language_tag: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tag type other than the text stand-in, as a caller may supply.
    #[derive(Clone, Debug, PartialEq)]
    struct Bcp47Tag {
        primary: &'static str,
        region: Option<&'static str>,
    }

    #[test]
    fn custom_language_tag_type_is_carried_through() {
        let metadata: DocumentMetadata<Bcp47Tag> = DocumentMetadata {
            language_tag: Some(Bcp47Tag {
                primary: "en",
                region: Some("US"),
            }),
            ..DocumentMetadata::default()
        };
        let copy = metadata.clone();
        assert_eq!(copy, metadata);
        assert_eq!(
            metadata.language_tag,
            Some(Bcp47Tag {
                primary: "en",
                region: Some("US"),
            })
        );
        let empty = DocumentMetadata::<Bcp47Tag>::default();
        assert!(empty.language_tag.is_none());
    }

    #[test]
    fn default_metadata_is_empty() {
        let metadata = DocumentMetadata::<LanguageTag>::default();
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
