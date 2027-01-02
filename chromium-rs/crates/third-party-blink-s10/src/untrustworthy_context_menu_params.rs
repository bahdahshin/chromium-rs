// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/context_menu_data/untrustworthy_context_menu_params.h`.
//!
//! The reader in [`crate::context_menu_mojom_traits`] sets every field, so the
//! struct has no `Default`.

use chromium_mojom::services::network::public::mojom::referrer_policy::ReferrerPolicy;
use chromium_mojom::third_party::blink::public::mojom::forms::form_control_type::FormControlType;
use chromium_mojom::third_party::blink::public::mojom::tokens::tokens::FrameToken;
use ui_gfx_s2::geometry::rect::Rect;
use url_s2::gurl::GURL;

use crate::context_menu_types::{
    AnnotationType, ContextMenuDataMediaType, CustomContextMenuItem, DOMNodeIdType, MenuSourceType,
};

/// `blink::UntrustworthyContextMenuParams`: the parameters of a context menu
/// that the renderer sends to the browser. The browser must not trust them.
///
/// The text fields are `std::u16string` in C++, kept as UTF-16 code units. The
/// charset is `std::string`, kept as bytes.
#[derive(Clone, Debug)]
pub struct UntrustworthyContextMenuParams {
    pub media_type: ContextMenuDataMediaType,
    pub x: i32,
    pub y: i32,
    pub link_url: GURL,
    pub link_text: Vec<u16>,
    pub unfiltered_link_url: GURL,
    pub src_url: GURL,
    pub has_image_contents: bool,
    pub node_bounds: Rect,
    pub image_replacement_frame_token: Option<FrameToken>,
    pub is_image_media_plugin_document: bool,
    pub media_flags: i32,
    pub selection_text: Vec<u16>,
    pub title_text: Vec<u16>,
    pub alt_text: Vec<u16>,
    pub suggested_filename: Vec<u16>,
    pub misspelled_word: Vec<u16>,
    pub dictionary_suggestions: Vec<Vec<u16>>,
    pub spellcheck_enabled: bool,
    pub is_editable: bool,
    pub writing_direction_default: i32,
    pub writing_direction_left_to_right: i32,
    pub writing_direction_right_to_left: i32,
    pub edit_flags: i32,
    pub frame_charset: Vec<u8>,
    pub referrer_policy: ReferrerPolicy,
    pub link_followed: GURL,
    pub custom_items: Vec<CustomContextMenuItem>,
    pub source_type: MenuSourceType,
    pub selection_rect: Rect,
    pub selection_start_offset: i32,
    pub annotation_type: Option<AnnotationType>,
    pub opened_from_interest_for: bool,
    pub interest_for_node_id: i32,
    pub form_control_type: Option<FormControlType>,
    pub is_content_editable_for_autofill: bool,
    pub field_renderer_id: DOMNodeIdType,
    pub form_renderer_id: DOMNodeIdType,
}
