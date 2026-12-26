// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/paint_preview/common/proto_validator.h` and `.cc`.

use chromium_proto::components::paint_preview::common::proto::paint_preview::{
    ContentIdEmbeddingTokenPairProto, LinkDataProto, MetadataProto, PaintPreviewFrameProto,
    PaintPreviewProto, RectProto,
};

fn rect_proto_valid(rect: &RectProto) -> bool {
    rect.has_x() && rect.has_y() && rect.has_width() && rect.has_height()
}

fn link_data_proto_valid(link_data: &LinkDataProto) -> bool {
    link_data.has_rect() && link_data.has_url() && rect_proto_valid(link_data.rect())
}

fn content_id_embedding_token_pair_proto_valid(
    content_id_embedding_token_pair: &ContentIdEmbeddingTokenPairProto,
) -> bool {
    content_id_embedding_token_pair.has_content_id()
        && content_id_embedding_token_pair.has_embedding_token_low()
        && content_id_embedding_token_pair.has_embedding_token_high()
}

fn paint_preview_frame_proto_valid(paint_preview_frame: &PaintPreviewFrameProto) -> bool {
    if !paint_preview_frame.has_embedding_token_low()
        || !paint_preview_frame.has_embedding_token_high()
        || !paint_preview_frame.has_is_main_frame()
    {
        return false;
    }
    for link_data in &paint_preview_frame.links {
        if !link_data_proto_valid(link_data) {
            return false;
        }
    }
    for content_id_embedding_token_pair in &paint_preview_frame.content_id_to_embedding_tokens {
        if !content_id_embedding_token_pair_proto_valid(content_id_embedding_token_pair) {
            return false;
        }
    }
    true
}

fn metadata_proto_valid(metadata: &MetadataProto) -> bool {
    metadata.has_url()
}

/// Verifies that all the expected fields of `paint_preview` are present. If this
/// returns true, the fields that `paint_preview.proto` marks as required are
/// present, here and in the subframes.
pub fn paint_preview_proto_valid(paint_preview: &PaintPreviewProto) -> bool {
    if !paint_preview.has_metadata()
        || !paint_preview.has_root_frame()
        || !metadata_proto_valid(paint_preview.metadata())
        || !paint_preview_frame_proto_valid(paint_preview.root_frame())
    {
        return false;
    }
    for subframe in &paint_preview.subframes {
        if !paint_preview_frame_proto_valid(subframe) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fully populated valid proto.
    fn create_populated_valid_proto() -> PaintPreviewProto {
        let mut proto = PaintPreviewProto::default();
        let metadata = proto.metadata.get_or_insert_with(Default::default);
        metadata.url = Some("https://www.example.com/".to_owned());
        metadata.version = Some(1);
        let root_frame = proto.root_frame.get_or_insert_with(Default::default);
        root_frame.embedding_token_low = Some(12345);
        root_frame.embedding_token_high = Some(67890);
        root_frame.is_main_frame = Some(true);
        root_frame.scroll_offset_x = Some(50);
        root_frame.scroll_offset_y = Some(100);
        root_frame.file_path = Some("/foo/bar".to_owned());
        let mut link = LinkDataProto {
            url: Some("https://www.chromium.org/".to_owned()),
            ..LinkDataProto::default()
        };
        link.rect = Some(RectProto {
            x: Some(1),
            y: Some(2),
            width: Some(3),
            height: Some(4),
            ..RectProto::default()
        });
        root_frame.links.push(link);
        let subframe_low = 654;
        let subframe_high = 7_321_981;
        root_frame
            .content_id_to_embedding_tokens
            .push(ContentIdEmbeddingTokenPairProto {
                content_id: Some(1),
                embedding_token_low: Some(subframe_low),
                embedding_token_high: Some(subframe_high),
                ..ContentIdEmbeddingTokenPairProto::default()
            });
        proto.subframes.push(PaintPreviewFrameProto {
            embedding_token_low: Some(subframe_low),
            embedding_token_high: Some(subframe_high),
            is_main_frame: Some(false),
            ..PaintPreviewFrameProto::default()
        });
        proto
    }

    fn root_frame_mut(proto: &mut PaintPreviewProto) -> &mut PaintPreviewFrameProto {
        proto.root_frame.get_or_insert_with(Default::default)
    }

    fn link_mut(proto: &mut PaintPreviewProto) -> &mut LinkDataProto {
        let root_frame = root_frame_mut(proto);
        &mut root_frame.links[0]
    }

    // Rect validation fails if the rect is missing any dimension.
    #[test]
    fn rect_validation() {
        let mut proto = create_populated_valid_proto();
        assert!(paint_preview_proto_valid(&proto));
        link_mut(&mut proto)
            .rect
            .get_or_insert_with(Default::default)
            .x = None;
        assert!(!paint_preview_proto_valid(&proto));

        let mut proto = create_populated_valid_proto();
        link_mut(&mut proto)
            .rect
            .get_or_insert_with(Default::default)
            .y = None;
        assert!(!paint_preview_proto_valid(&proto));

        let mut proto = create_populated_valid_proto();
        link_mut(&mut proto)
            .rect
            .get_or_insert_with(Default::default)
            .width = None;
        assert!(!paint_preview_proto_valid(&proto));

        let mut proto = create_populated_valid_proto();
        link_mut(&mut proto)
            .rect
            .get_or_insert_with(Default::default)
            .height = None;
        assert!(!paint_preview_proto_valid(&proto));
    }

    // Link validation fails if it is missing a url or rect.
    #[test]
    fn link_data_validation() {
        let mut proto = create_populated_valid_proto();
        link_mut(&mut proto).url = None;
        assert!(!paint_preview_proto_valid(&proto));

        let mut proto = create_populated_valid_proto();
        link_mut(&mut proto).rect = None;
        assert!(!paint_preview_proto_valid(&proto));
    }

    // Content ID and embedding token pair validation fails if any field is missing.
    #[test]
    fn content_id_embedding_token_pair_validation() {
        let mut proto = create_populated_valid_proto();
        root_frame_mut(&mut proto).content_id_to_embedding_tokens[0].content_id = None;
        assert!(!paint_preview_proto_valid(&proto));

        let mut proto = create_populated_valid_proto();
        root_frame_mut(&mut proto).content_id_to_embedding_tokens[0].embedding_token_low = None;
        assert!(!paint_preview_proto_valid(&proto));

        let mut proto = create_populated_valid_proto();
        root_frame_mut(&mut proto).content_id_to_embedding_tokens[0].embedding_token_high = None;
        assert!(!paint_preview_proto_valid(&proto));
    }

    // Frame validation fails if the embedding token or main frame fields are missing.
    #[test]
    fn paint_preview_frame_proto_validation() {
        let mut proto = create_populated_valid_proto();
        root_frame_mut(&mut proto).embedding_token_low = None;
        assert!(!paint_preview_proto_valid(&proto));

        let mut proto = create_populated_valid_proto();
        root_frame_mut(&mut proto).embedding_token_high = None;
        assert!(!paint_preview_proto_valid(&proto));

        let mut proto = create_populated_valid_proto();
        root_frame_mut(&mut proto).embedding_token_high = None;
        assert!(!paint_preview_proto_valid(&proto));

        let mut proto = create_populated_valid_proto();
        root_frame_mut(&mut proto).is_main_frame = None;
        assert!(!paint_preview_proto_valid(&proto));
    }

    // Metadata validation fails if the url is missing.
    #[test]
    fn metadata_validation() {
        let mut proto = create_populated_valid_proto();
        proto.metadata.get_or_insert_with(Default::default).url = None;
        assert!(!paint_preview_proto_valid(&proto));
    }

    // Proto validation succeeds unless the root frame or metadata is missing, or a
    // subframe is invalid.
    #[test]
    fn paint_preview_validation() {
        let mut proto = create_populated_valid_proto();
        assert!(paint_preview_proto_valid(&proto));

        proto.metadata = None;
        assert!(!paint_preview_proto_valid(&proto));

        let mut proto = create_populated_valid_proto();
        proto.root_frame = None;
        assert!(!paint_preview_proto_valid(&proto));

        let mut proto = create_populated_valid_proto();
        proto.subframes.push(PaintPreviewFrameProto::default());
        assert!(!paint_preview_proto_valid(&proto));
    }
}
