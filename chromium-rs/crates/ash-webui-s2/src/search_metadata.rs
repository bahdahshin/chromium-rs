// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/help_app_ui/search/search_metadata.{h,cc}`.
//!
//! `std::u16string` is kept as `Vec<u16>`, so that unpaired surrogates survive.

/// `ash::help_app::SearchMetadata`.
#[derive(Debug, Default)]
pub struct SearchMetadata {
    /// Localized title.
    pub title: Vec<u16>,
    /// Localized main category.
    pub main_category: Vec<u16>,
    /// The URL path containing the relevant content, which may or may not
    /// contain URL parameters. For example, if the help content is at
    /// chrome://help-app/help/sub/3399763/id/1282338#install-user, then this
    /// field would be "help/sub/3399763/id/1282338#install-user".
    pub url_path_with_parameters: Vec<u8>,
}

impl SearchMetadata {
    /// `SearchMetadata(title, main_category, url_path_with_parameters)`.
    pub fn new(
        title: Vec<u16>,
        main_category: Vec<u16>,
        url_path_with_parameters: Vec<u8>,
    ) -> Self {
        Self {
            title,
            main_category,
            url_path_with_parameters,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty() {
        let metadata = SearchMetadata::default();
        assert!(metadata.title.is_empty());
        assert!(metadata.main_category.is_empty());
        assert!(metadata.url_path_with_parameters.is_empty());
    }

    #[test]
    fn constructor_copies_fields() {
        let title: Vec<u16> = "Install".encode_utf16().collect();
        let category: Vec<u16> = "Help".encode_utf16().collect();
        let metadata = SearchMetadata::new(
            title.clone(),
            category.clone(),
            b"help/sub/3399763/id/1282338#install-user".to_vec(),
        );
        assert_eq!(metadata.title, title);
        assert_eq!(metadata.main_category, category);
        assert_eq!(
            metadata.url_path_with_parameters,
            b"help/sub/3399763/id/1282338#install-user".to_vec()
        );
    }

    #[test]
    fn keeps_unpaired_surrogate() {
        let title = vec![0xD800_u16, 0x0041];
        let metadata = SearchMetadata::new(title.clone(), Vec::new(), Vec::new());
        assert_eq!(metadata.title, title);
    }
}
