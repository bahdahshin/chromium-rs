// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/context_menu_data/context_menu_mojom_traits.cc`:
//! the reader of `UntrustworthyContextMenuParams`.
//!
//! The generated data view of the mojom struct is not in `chromium-mojom`. The
//! reads and getters that the reader calls are the trait
//! [`UntrustworthyContextMenuParamsDataView`], which the caller supplies.

use chromium_mojom::services::network::public::mojom::referrer_policy::ReferrerPolicy;
use chromium_mojom::third_party::blink::public::mojom::forms::form_control_type::FormControlType;
use chromium_mojom::third_party::blink::public::mojom::tokens::tokens::FrameToken;
use ui_gfx_s2::geometry::rect::Rect;
use url_s2::gurl::GURL;

use crate::context_menu_types::{
    AnnotationType, ContextMenuDataMediaType, CustomContextMenuItem, DOMNodeIdType, MenuSourceType,
};
use crate::untrustworthy_context_menu_params::UntrustworthyContextMenuParams;

/// The data view of `blink::mojom::UntrustworthyContextMenuParams`.
///
/// Each `read_*` method is a generated `Read...` call. It returns `None` when
/// the value cannot be read, which makes the whole message invalid. An
/// optional field is read as `Some(None)` when it is absent. A getter is a
/// generated plain accessor.
pub trait UntrustworthyContextMenuParamsDataView {
    fn read_media_type(&self) -> Option<ContextMenuDataMediaType>;
    fn read_link_url(&self) -> Option<GURL>;
    fn read_link_text(&self) -> Option<Vec<u16>>;
    fn read_unfiltered_link_url(&self) -> Option<GURL>;
    fn read_src_url(&self) -> Option<GURL>;
    fn read_node_bounds(&self) -> Option<Rect>;
    fn read_selection_text(&self) -> Option<Vec<u16>>;
    fn read_title_text(&self) -> Option<Vec<u16>>;
    fn read_alt_text(&self) -> Option<Vec<u16>>;
    fn read_suggested_filename(&self) -> Option<Vec<u16>>;
    fn read_misspelled_word(&self) -> Option<Vec<u16>>;
    fn read_dictionary_suggestions(&self) -> Option<Vec<Vec<u16>>>;
    fn read_frame_charset(&self) -> Option<Vec<u8>>;
    fn read_referrer_policy(&self) -> Option<ReferrerPolicy>;
    fn read_link_followed(&self) -> Option<GURL>;
    fn read_custom_items(&self) -> Option<Vec<CustomContextMenuItem>>;
    fn read_source_type(&self) -> Option<MenuSourceType>;
    fn read_selection_rect(&self) -> Option<Rect>;
    fn read_form_control_type(&self) -> Option<Option<FormControlType>>;
    fn read_form_renderer_id(&self) -> Option<DOMNodeIdType>;
    fn read_field_renderer_id(&self) -> Option<DOMNodeIdType>;
    fn read_image_replacement_frame_token(&self) -> Option<Option<FrameToken>>;

    fn x(&self) -> i32;
    fn y(&self) -> i32;
    fn has_image_contents(&self) -> bool;
    fn is_image_media_plugin_document(&self) -> bool;
    fn media_flags(&self) -> i32;
    fn spellcheck_enabled(&self) -> bool;
    fn is_editable(&self) -> bool;
    fn writing_direction_default(&self) -> i32;
    fn writing_direction_left_to_right(&self) -> i32;
    fn writing_direction_right_to_left(&self) -> i32;
    fn edit_flags(&self) -> i32;
    fn selection_start_offset(&self) -> i32;
    fn annotation_type(&self) -> Option<AnnotationType>;
    fn opened_from_interest_for(&self) -> bool;
    fn interest_for_node_id(&self) -> i32;
    fn is_content_editable_for_autofill(&self) -> bool;
}

/// `StructTraits<UntrustworthyContextMenuParamsDataView, UntrustworthyContextMenuParams>::Read`.
///
/// The reads run in the order of the C++. If one of them fails, the result is
/// `None`, and the remaining reads are not made.
pub fn read(
    data: &impl UntrustworthyContextMenuParamsDataView,
) -> Option<UntrustworthyContextMenuParams> {
    let media_type = data.read_media_type()?;
    let link_url = data.read_link_url()?;
    let link_text = data.read_link_text()?;
    let unfiltered_link_url = data.read_unfiltered_link_url()?;
    let src_url = data.read_src_url()?;
    let node_bounds = data.read_node_bounds()?;
    let selection_text = data.read_selection_text()?;
    let title_text = data.read_title_text()?;
    let alt_text = data.read_alt_text()?;
    let suggested_filename = data.read_suggested_filename()?;
    let misspelled_word = data.read_misspelled_word()?;
    let dictionary_suggestions = data.read_dictionary_suggestions()?;
    let frame_charset = data.read_frame_charset()?;
    let referrer_policy = data.read_referrer_policy()?;
    let link_followed = data.read_link_followed()?;
    let custom_items = data.read_custom_items()?;
    let source_type = data.read_source_type()?;
    let selection_rect = data.read_selection_rect()?;
    let form_control_type = data.read_form_control_type()?;
    let form_renderer_id = data.read_form_renderer_id()?;
    let field_renderer_id = data.read_field_renderer_id()?;
    let image_replacement_frame_token = data.read_image_replacement_frame_token()?;

    Some(UntrustworthyContextMenuParams {
        media_type,
        x: data.x(),
        y: data.y(),
        link_url,
        link_text,
        unfiltered_link_url,
        src_url,
        has_image_contents: data.has_image_contents(),
        node_bounds,
        image_replacement_frame_token,
        is_image_media_plugin_document: data.is_image_media_plugin_document(),
        media_flags: data.media_flags(),
        selection_text,
        title_text,
        alt_text,
        suggested_filename,
        misspelled_word,
        dictionary_suggestions,
        spellcheck_enabled: data.spellcheck_enabled(),
        is_editable: data.is_editable(),
        writing_direction_default: data.writing_direction_default(),
        writing_direction_left_to_right: data.writing_direction_left_to_right(),
        writing_direction_right_to_left: data.writing_direction_right_to_left(),
        edit_flags: data.edit_flags(),
        frame_charset,
        referrer_policy,
        link_followed,
        custom_items,
        source_type,
        selection_rect,
        selection_start_offset: data.selection_start_offset(),
        annotation_type: data.annotation_type(),
        opened_from_interest_for: data.opened_from_interest_for(),
        interest_for_node_id: data.interest_for_node_id(),
        form_control_type,
        is_content_editable_for_autofill: data.is_content_editable_for_autofill(),
        field_renderer_id,
        form_renderer_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A view whose values are fixed, except that the read named by
    /// `failing_read` fails.
    struct FakeView {
        failing_read: Option<&'static str>,
    }

    impl FakeView {
        fn read<T>(&self, name: &'static str, value: T) -> Option<T> {
            if self.failing_read == Some(name) {
                None
            } else {
                Some(value)
            }
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    impl UntrustworthyContextMenuParamsDataView for FakeView {
        fn read_media_type(&self) -> Option<ContextMenuDataMediaType> {
            self.read("media_type", ContextMenuDataMediaType::kImage)
        }
        fn read_link_url(&self) -> Option<GURL> {
            self.read("link_url", url_parse_s1::gurl("https://example.com/link"))
        }
        fn read_link_text(&self) -> Option<Vec<u16>> {
            self.read("link_text", utf16("link text"))
        }
        fn read_unfiltered_link_url(&self) -> Option<GURL> {
            self.read(
                "unfiltered_link_url",
                url_parse_s1::gurl("https://example.com/raw"),
            )
        }
        fn read_src_url(&self) -> Option<GURL> {
            self.read(
                "src_url",
                url_parse_s1::gurl("https://example.com/image.png"),
            )
        }
        fn read_node_bounds(&self) -> Option<Rect> {
            self.read("node_bounds", Rect::from_xywh(1, 2, 30, 40))
        }
        fn read_selection_text(&self) -> Option<Vec<u16>> {
            self.read("selection_text", utf16("selected"))
        }
        fn read_title_text(&self) -> Option<Vec<u16>> {
            self.read("title_text", utf16("title"))
        }
        fn read_alt_text(&self) -> Option<Vec<u16>> {
            self.read("alt_text", utf16("alt"))
        }
        fn read_suggested_filename(&self) -> Option<Vec<u16>> {
            self.read("suggested_filename", utf16("image.png"))
        }
        fn read_misspelled_word(&self) -> Option<Vec<u16>> {
            self.read("misspelled_word", utf16("wrod"))
        }
        fn read_dictionary_suggestions(&self) -> Option<Vec<Vec<u16>>> {
            self.read("dictionary_suggestions", vec![utf16("word")])
        }
        fn read_frame_charset(&self) -> Option<Vec<u8>> {
            self.read("frame_charset", b"utf-8".to_vec())
        }
        fn read_referrer_policy(&self) -> Option<ReferrerPolicy> {
            self.read("referrer_policy", ReferrerPolicy::kDefault)
        }
        fn read_link_followed(&self) -> Option<GURL> {
            self.read(
                "link_followed",
                url_parse_s1::gurl("https://example.com/followed"),
            )
        }
        fn read_custom_items(&self) -> Option<Vec<CustomContextMenuItem>> {
            self.read(
                "custom_items",
                vec![CustomContextMenuItem {
                    label: utf16("Custom"),
                    action: 9,
                    enabled: true,
                    ..Default::default()
                }],
            )
        }
        fn read_source_type(&self) -> Option<MenuSourceType> {
            self.read("source_type", MenuSourceType::kMouse)
        }
        fn read_selection_rect(&self) -> Option<Rect> {
            self.read("selection_rect", Rect::from_xywh(5, 6, 7, 8))
        }
        fn read_form_control_type(&self) -> Option<Option<FormControlType>> {
            self.read("form_control_type", Some(FormControlType::kInputText))
        }
        fn read_form_renderer_id(&self) -> Option<DOMNodeIdType> {
            self.read("form_renderer_id", DOMNodeIdType(11))
        }
        fn read_field_renderer_id(&self) -> Option<DOMNodeIdType> {
            self.read("field_renderer_id", DOMNodeIdType(12))
        }
        fn read_image_replacement_frame_token(&self) -> Option<Option<FrameToken>> {
            self.read("image_replacement_frame_token", None)
        }

        fn x(&self) -> i32 {
            13
        }
        fn y(&self) -> i32 {
            14
        }
        fn has_image_contents(&self) -> bool {
            true
        }
        fn is_image_media_plugin_document(&self) -> bool {
            false
        }
        fn media_flags(&self) -> i32 {
            3
        }
        fn spellcheck_enabled(&self) -> bool {
            true
        }
        fn is_editable(&self) -> bool {
            true
        }
        fn writing_direction_default(&self) -> i32 {
            1
        }
        fn writing_direction_left_to_right(&self) -> i32 {
            2
        }
        fn writing_direction_right_to_left(&self) -> i32 {
            4
        }
        fn edit_flags(&self) -> i32 {
            15
        }
        fn selection_start_offset(&self) -> i32 {
            16
        }
        fn annotation_type(&self) -> Option<AnnotationType> {
            Some(AnnotationType::kTextFinder)
        }
        fn opened_from_interest_for(&self) -> bool {
            true
        }
        fn interest_for_node_id(&self) -> i32 {
            17
        }
        fn is_content_editable_for_autofill(&self) -> bool {
            false
        }
    }

    const READS: [&str; 22] = [
        "media_type",
        "link_url",
        "link_text",
        "unfiltered_link_url",
        "src_url",
        "node_bounds",
        "selection_text",
        "title_text",
        "alt_text",
        "suggested_filename",
        "misspelled_word",
        "dictionary_suggestions",
        "frame_charset",
        "referrer_policy",
        "link_followed",
        "custom_items",
        "source_type",
        "selection_rect",
        "form_control_type",
        "form_renderer_id",
        "field_renderer_id",
        "image_replacement_frame_token",
    ];

    #[test]
    fn read_copies_every_field() {
        let params = read(&FakeView { failing_read: None }).expect("every read succeeds");

        assert_eq!(ContextMenuDataMediaType::kImage, params.media_type);
        assert_eq!((13, 14), (params.x, params.y));
        assert_eq!(utf16("link text"), params.link_text);
        assert_eq!(Rect::from_xywh(1, 2, 30, 40), params.node_bounds);
        assert_eq!(vec![utf16("word")], params.dictionary_suggestions);
        assert_eq!(b"utf-8".to_vec(), params.frame_charset);
        assert_eq!(ReferrerPolicy::kDefault, params.referrer_policy);
        assert_eq!(1, params.custom_items.len());
        assert_eq!(9, params.custom_items[0].action);
        assert_eq!(MenuSourceType::kMouse, params.source_type);
        assert_eq!(Some(FormControlType::kInputText), params.form_control_type);
        assert_eq!(DOMNodeIdType(11), params.form_renderer_id);
        assert_eq!(DOMNodeIdType(12), params.field_renderer_id);
        assert_eq!(None, params.image_replacement_frame_token);
        assert_eq!(
            (1, 2, 4),
            (
                params.writing_direction_default,
                params.writing_direction_left_to_right,
                params.writing_direction_right_to_left,
            )
        );
        assert_eq!(Some(AnnotationType::kTextFinder), params.annotation_type);
        assert!(params.opened_from_interest_for);
        assert_eq!(17, params.interest_for_node_id);
        assert!(!params.is_content_editable_for_autofill);
    }

    #[test]
    fn a_failed_read_makes_the_whole_value_invalid() {
        for name in READS {
            let view = FakeView {
                failing_read: Some(name),
            };
            assert!(
                read(&view).is_none(),
                "a failed {name} read must fail the value"
            );
        }
    }
}
