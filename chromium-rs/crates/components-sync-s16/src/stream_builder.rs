// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/test/stream_builder.{h,cc}`: builders of
//! stream structures, content and update requests for the tests.

use chromium_base::time::Time;
use chromium_proto::components::feed::core::proto::v2::store::{
    Content, DataOperation, StreamSharedState, StreamStructure, StreamStructure_Operation,
    StreamStructure_Type,
};
use chromium_proto::components::feed::core::proto::v2::wire::content_id::{
    ContentId, ContentId_Type,
};
use chromium_proto::components::feed::core::proto::v2::wire::eventid::EventIdMessage;
use chromium_proto::components::feed::core::proto::v2::wire::stream_structure::PrefetchMetadata;
use chromium_proto::wire::Message;
use components_feed_s1::feedstore_util::{
    content_hash_from_prefetch_metadata, set_last_added_time, stream_key,
};
use components_feed_s1::protocol_translator::{
    StreamModelUpdateRequest, StreamModelUpdateRequestSource,
};
use components_signin_s6::stream_type::StreamType;
use components_signin_s6::types::StreamKind;

/// `kTestTimeEpoch`.
pub fn test_time_epoch() -> Time {
    Time::UNIX_EPOCH
}

/// `TestAccountInfo()`: the e-mail address and the Gaia ID of the test user.
pub const TEST_EMAIL: &str = "user@foo";
pub const TEST_GAIA: &str = "gaia";

pub fn make_content_id(ty: ContentId_Type, content_domain: &str, id_number: i32) -> ContentId {
    ContentId {
        content_domain: Some(content_domain.to_string()),
        r#type: Some(ty.0),
        id: Some(id_number as u64),
        ..ContentId::default()
    }
}

pub fn make_cluster_id(id_number: i32) -> ContentId {
    make_content_id(ContentId_Type::CLUSTER, "content", id_number)
}

pub fn make_content_content_id(id_number: i32) -> ContentId {
    make_content_id(ContentId_Type::FEATURE, "stories", id_number)
}

pub fn make_notice_card_content_content_id(id_number: i32) -> ContentId {
    make_content_id(ContentId_Type::FEATURE, "privacynoticecard.f", id_number)
}

pub fn make_shared_state_content_id(id_number: i32) -> ContentId {
    make_content_id(ContentId_Type::TYPE_UNDEFINED, "shared", id_number)
}

pub fn make_root_id(id_number: i32) -> ContentId {
    make_content_id(ContentId_Type::TYPE_UNDEFINED, "root", id_number)
}

pub fn make_shared_state_id(id_number: i32) -> ContentId {
    make_content_id(ContentId_Type::TYPE_UNDEFINED, "render_data", id_number)
}

/// `MakeRootEventId`: the serialized `EventIdMessage` with the given time.
pub fn make_root_event_id(id_number: i32) -> Vec<u8> {
    EventIdMessage {
        time_usec: Some(i64::from(id_number)),
        ..EventIdMessage::default()
    }
    .encode()
}

pub fn make_stream(id_number: i32) -> StreamStructure {
    StreamStructure {
        r#type: StreamStructure_Type::STREAM,
        operation: StreamStructure_Operation::UPDATE_OR_APPEND,
        is_root: true,
        content_id: Some(make_root_id(id_number)),
        ..StreamStructure::default()
    }
}

pub fn make_cluster(id_number: i32, parent: ContentId) -> StreamStructure {
    StreamStructure {
        r#type: StreamStructure_Type::GROUP,
        operation: StreamStructure_Operation::UPDATE_OR_APPEND,
        content_id: Some(make_cluster_id(id_number)),
        parent_id: Some(parent),
        ..StreamStructure::default()
    }
}

pub fn make_notice_card_cluster(id_number: i32, parent: ContentId) -> StreamStructure {
    make_cluster(id_number, parent)
}

pub fn make_content_node(id_number: i32, parent: ContentId) -> StreamStructure {
    StreamStructure {
        r#type: StreamStructure_Type::CONTENT,
        operation: StreamStructure_Operation::UPDATE_OR_APPEND,
        content_id: Some(make_content_content_id(id_number)),
        parent_id: Some(parent),
        ..StreamStructure::default()
    }
}

pub fn make_notice_card_content_node(id_number: i32, parent: ContentId) -> StreamStructure {
    StreamStructure {
        r#type: StreamStructure_Type::CONTENT,
        operation: StreamStructure_Operation::UPDATE_OR_APPEND,
        content_id: Some(make_notice_card_content_content_id(id_number)),
        parent_id: Some(parent),
        ..StreamStructure::default()
    }
}

pub fn make_remove(id: ContentId) -> StreamStructure {
    StreamStructure {
        operation: StreamStructure_Operation::REMOVE,
        content_id: Some(id),
        ..StreamStructure::default()
    }
}

pub fn make_clear_all() -> StreamStructure {
    StreamStructure {
        operation: StreamStructure_Operation::CLEAR_ALL,
        ..StreamStructure::default()
    }
}

pub fn make_shared_state(id_number: i32) -> StreamSharedState {
    StreamSharedState {
        content_id: Some(make_shared_state_id(id_number)),
        shared_state_data: format!("ss:{id_number}").into_bytes(),
        ..StreamSharedState::default()
    }
}

pub fn make_content(id_number: i32) -> Content {
    let suffix = id_number.to_string();
    let prefetch_metadata = PrefetchMetadata {
        uri: Some(format!("http://content{suffix}")),
        title: Some(format!("title{suffix}")),
        publisher: Some(format!("publisher{suffix}")),
        snippet: Some(format!("snippet{suffix}")),
        image_url: Some(format!("http://image{suffix}")),
        favicon_url: Some(format!("http://favicon{suffix}")),
        badge_id: Some(format!("app/badge{suffix}")),
        ..PrefetchMetadata::default()
    };
    Content {
        content_id: Some(make_content_content_id(id_number)),
        frame: format!("f:{suffix}").into_bytes(),
        prefetch_metadata: vec![prefetch_metadata],
        ..Content::default()
    }
}

pub fn make_notice_card_content(id_number: i32) -> Content {
    Content {
        content_id: Some(make_notice_card_content_content_id(id_number)),
        frame: "f:0".to_string().into_bytes(),
        ..Content::default()
    }
}

/// `MakeOperation(StreamStructure)`.
pub fn make_structure_operation(structure: StreamStructure) -> DataOperation {
    DataOperation {
        structure: Some(structure),
        ..DataOperation::default()
    }
}

/// `MakeOperation(Content)`.
pub fn make_content_operation(content: Content) -> DataOperation {
    DataOperation {
        content: Some(content),
        ..DataOperation::default()
    }
}

/// `MakeTypicalStreamOperations`: a root with clusters 0 and 1, and content 0
/// and 1 in them.
pub fn make_typical_stream_operations() -> Vec<DataOperation> {
    vec![
        make_structure_operation(make_stream(0)),
        make_structure_operation(make_cluster(0, make_root_id(0))),
        make_structure_operation(make_content_node(0, make_cluster_id(0))),
        make_content_operation(make_content(0)),
        make_structure_operation(make_cluster(1, make_root_id(0))),
        make_structure_operation(make_content_node(1, make_cluster_id(1))),
        make_content_operation(make_content(1)),
    ]
}

/// `StreamModelUpdateRequestGenerator`.
#[derive(Clone, Debug)]
pub struct StreamModelUpdateRequestGenerator {
    pub last_added_time: Time,
    pub signed_in: bool,
    pub email: String,
    pub gaia: String,
    pub logging_enabled: bool,
    pub privacy_notice_fulfilled: bool,
    pub event_id_number: i32,
    pub stream_key: String,
}

impl Default for StreamModelUpdateRequestGenerator {
    fn default() -> Self {
        Self {
            last_added_time: test_time_epoch(),
            signed_in: true,
            email: TEST_EMAIL.to_string(),
            gaia: TEST_GAIA.to_string(),
            logging_enabled: true,
            privacy_notice_fulfilled: false,
            event_id_number: 123,
            stream_key: stream_key(&StreamType::new(StreamKind::ForYou)),
        }
    }
}

fn add_content_hashes(
    content: &Content,
    stream_data: &mut chromium_proto::components::feed::core::proto::v2::store::StreamData,
) {
    for metadata in &content.prefetch_metadata {
        stream_data.content_hashes.push(
            chromium_proto::components::feed::core::proto::v2::store::StreamContentHashList {
                hashes: vec![content_hash_from_prefetch_metadata(metadata) as u32],
                ..Default::default()
            },
        );
    }
}

impl StreamModelUpdateRequestGenerator {
    /// `MakeFirstPage`: a first page with `num_cards` cards from
    /// `first_cluster_id` on.
    pub fn make_first_page(
        &self,
        first_cluster_id: i32,
        num_cards: i32,
    ) -> Box<StreamModelUpdateRequest> {
        let id_numbers: Vec<i32> = (first_cluster_id..first_cluster_id + num_cards).collect();
        self.make_first_page_with_specific_contents(&id_numbers)
    }

    /// `MakeFirstPageWithSpecificContents`.
    pub fn make_first_page_with_specific_contents(
        &self,
        id_numbers: &[i32],
    ) -> Box<StreamModelUpdateRequest> {
        let mut initial_update = StreamModelUpdateRequest {
            source: StreamModelUpdateRequestSource::InitialLoadFromStore,
            stream_structures: vec![make_clear_all(), make_stream(0)],
            ..StreamModelUpdateRequest::default()
        };
        if let Some(&first_cluster_id) = id_numbers.first() {
            let include_notice_card = self.privacy_notice_fulfilled && first_cluster_id == 0;
            for &i in id_numbers {
                if include_notice_card && i == first_cluster_id {
                    initial_update.content.push(make_notice_card_content(i));
                    initial_update
                        .stream_structures
                        .push(make_notice_card_cluster(i, make_root_id(0)));
                    initial_update
                        .stream_structures
                        .push(make_notice_card_content_node(i, make_cluster_id(i)));
                } else {
                    initial_update.content.push(make_content(i));
                    initial_update
                        .stream_structures
                        .push(make_cluster(i, make_root_id(0)));
                    initial_update
                        .stream_structures
                        .push(make_content_node(i, make_cluster_id(i)));
                }
            }
            initial_update
                .shared_states
                .push(make_shared_state(first_cluster_id));
            initial_update
                .stream_data
                .shared_state_ids
                .push(make_shared_state_id(first_cluster_id));
        }
        initial_update.stream_data.content_id = Some(make_root_id(0));
        initial_update.stream_data.root_event_id = make_root_event_id(self.event_id_number);
        initial_update.stream_data.next_page_token = b"page-2".to_vec();
        initial_update.stream_data.signed_in = self.signed_in;
        if self.signed_in {
            initial_update.stream_data.email = self.email.clone();
            initial_update.stream_data.gaia = self.gaia.clone();
        }
        initial_update.stream_data.logging_enabled = self.logging_enabled;
        initial_update.stream_data.privacy_notice_fulfilled = self.privacy_notice_fulfilled;
        initial_update.stream_data.stream_key = self.stream_key.clone();
        for content in &initial_update.content {
            add_content_hashes(content, &mut initial_update.stream_data);
        }
        set_last_added_time(self.last_added_time, &mut initial_update.stream_data);
        Box::new(initial_update)
    }

    /// `MakeNextPage`: the page with the two cards `2 * page_number - 2` and
    /// `2 * page_number - 1`.
    pub fn make_next_page(
        &self,
        page_number: i32,
        source: StreamModelUpdateRequestSource,
    ) -> Box<StreamModelUpdateRequest> {
        let i = 2 * page_number - 2;
        let j = i + 1;
        let mut initial_update = StreamModelUpdateRequest {
            source,
            ..StreamModelUpdateRequest::default()
        };
        initial_update.content.push(make_content(i));
        initial_update.content.push(make_content(j));
        initial_update.stream_structures = vec![
            make_stream(0),
            make_cluster(i, make_root_id(0)),
            make_content_node(i, make_cluster_id(i)),
            make_cluster(j, make_root_id(0)),
            make_content_node(j, make_cluster_id(j)),
        ];
        initial_update
            .shared_states
            .push(make_shared_state(page_number));
        initial_update.stream_data.content_id = Some(make_root_id(0));
        // This is a different event ID than the first page.
        initial_update.stream_data.root_event_id = make_root_event_id(1000 + page_number);
        initial_update
            .stream_data
            .shared_state_ids
            .push(make_shared_state_id(page_number));
        initial_update.stream_data.next_page_token =
            format!("page-{}", page_number + 1).into_bytes();
        initial_update.stream_data.signed_in = self.signed_in;
        if self.signed_in {
            initial_update.stream_data.email = self.email.clone();
            initial_update.stream_data.gaia = self.gaia.clone();
        }
        initial_update.stream_data.logging_enabled = self.logging_enabled;
        initial_update.stream_data.privacy_notice_fulfilled = self.privacy_notice_fulfilled;
        add_content_hashes(&make_content(i), &mut initial_update.stream_data);
        add_content_hashes(&make_content(j), &mut initial_update.stream_data);
        set_last_added_time(self.last_added_time, &mut initial_update.stream_data);
        Box::new(initial_update)
    }
}

/// `MakeEmptyModelState`.
pub fn make_empty_model_state() -> Box<StreamModelUpdateRequest> {
    let generator = StreamModelUpdateRequestGenerator {
        last_added_time: test_time_epoch(),
        signed_in: true,
        logging_enabled: true,
        privacy_notice_fulfilled: false,
        ..StreamModelUpdateRequestGenerator::default()
    };
    generator.make_first_page(0, 0)
}

/// `MakeTypicalInitialModelState`.
pub fn make_typical_initial_model_state(
    first_cluster_id: i32,
    last_added_time: Time,
    signed_in: bool,
    logging_enabled: bool,
    privacy_notice_fulfilled: bool,
    stream_key: String,
) -> Box<StreamModelUpdateRequest> {
    let generator = StreamModelUpdateRequestGenerator {
        last_added_time,
        signed_in,
        logging_enabled,
        privacy_notice_fulfilled,
        stream_key,
        ..StreamModelUpdateRequestGenerator::default()
    };
    generator.make_first_page(first_cluster_id, 2)
}

/// `MakeTypicalNextPageState`.
pub fn make_typical_next_page_state(
    page_number: i32,
    last_added_time: Time,
    signed_in: bool,
    logging_enabled: bool,
    privacy_notice_fulfilled: bool,
    source: StreamModelUpdateRequestSource,
) -> Box<StreamModelUpdateRequest> {
    let generator = StreamModelUpdateRequestGenerator {
        last_added_time,
        signed_in,
        logging_enabled,
        privacy_notice_fulfilled,
        ..StreamModelUpdateRequestGenerator::default()
    };
    generator.make_next_page(page_number, source)
}
