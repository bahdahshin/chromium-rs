// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/mahi/public/cpp/mahi_types.h` and `.cc`.
//!
//! The C++ `std::u16string` fields are `Vec<u16>`, so that unpaired surrogates
//! are kept. A C++ default-constructed `base::UnguessableToken` is the empty
//! token, which is `None` here.

use chromium_base::token::UnguessableToken;
use ui_gfx_s1::image_skia::ImageSkia;
use ui_gfx_s2::geometry::rect::Rect;
use url_s2::gurl::GURL;

/// `chromeos::MahiActionType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MahiActionType {
    #[default]
    None,
    Summary,
    Outline,
    Settings,
    QA,
    Elucidation,
    SummaryOfSelection,
}

/// `chromeos::MahiPageInfo`.
#[derive(Clone, Default)]
pub struct MahiPageInfo {
    pub client_id: Option<UnguessableToken>,
    pub page_id: Option<UnguessableToken>,
    pub url: GURL,
    pub title: Vec<u16>,
    pub favicon_image: ImageSkia,
    /// `std::optional<bool>`: `None` until the distillability is checked.
    pub is_distillable: Option<bool>,
    pub is_incognito: bool,
}

/// `chromeos::MahiContextMenuRequest`.
#[derive(Clone, Debug, PartialEq)]
pub struct MahiContextMenuRequest {
    pub display_id: i64,
    pub action_type: MahiActionType,
    pub question: Option<Vec<u16>>,
    pub mahi_menu_bounds: Option<Rect>,
}

impl Default for MahiContextMenuRequest {
    fn default() -> Self {
        Self {
            display_id: -1,
            action_type: MahiActionType::None,
            question: None,
            mahi_menu_bounds: None,
        }
    }
}

/// `chromeos::MahiPageContent`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MahiPageContent {
    pub client_id: Option<UnguessableToken>,
    pub page_id: Option<UnguessableToken>,
    pub page_content: Vec<u16>,
}

/// `chromeos::MahiGetContentCallback`.
pub type MahiGetContentCallback = Box<dyn FnOnce(Option<MahiPageContent>)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_type_defaults_to_none() {
        assert_eq!(MahiActionType::default(), MahiActionType::None);
    }

    #[test]
    fn page_info_defaults_match_the_cpp() {
        let info = MahiPageInfo::default();
        assert_eq!(info.client_id, None);
        assert_eq!(info.page_id, None);
        assert!(info.title.is_empty());
        assert_eq!(info.is_distillable, None);
        assert!(!info.is_incognito);
    }

    #[test]
    fn context_menu_request_display_id_defaults_to_minus_one() {
        let request = MahiContextMenuRequest::default();
        assert_eq!(request.display_id, -1);
        assert_eq!(request.action_type, MahiActionType::None);
        assert_eq!(request.question, None);
        assert_eq!(request.mahi_menu_bounds, None);
    }

    #[test]
    fn page_content_keeps_unpaired_surrogates() {
        let content = MahiPageContent {
            client_id: None,
            page_id: None,
            page_content: vec![0xD800, 0x0041],
        };
        assert_eq!(content.page_content, vec![0xD800, 0x0041]);
        assert_eq!(MahiPageContent::default().page_content.len(), 0);
    }
}
