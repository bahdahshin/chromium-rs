// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/feedstore_util.{h,cc}`: helpers for the
//! feed store protos, in the `feedstore` namespace of the C++.
//!
//! The C++ reads `base::Time::Now()` in two functions. Here the caller gives
//! the time: see [`maybe_update_session_id`] and [`create_doc_view`].

use std::collections::BTreeSet;

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::feed::core::proto::v2::store::{
    DocView, Metadata, Metadata_SessionID, Metadata_StreamMetadata,
    Metadata_StreamMetadata_ContentLifetime, StreamData,
};
use chromium_proto::components::feed::core::proto::v2::wire::consistency_token::ConsistencyToken;
use chromium_proto::components::feed::core::proto::v2::wire::stream_structure::PrefetchMetadata;
use components_signin_s6::config::get_feed_config;
use components_signin_s6::stream_type::StreamType;
use components_signin_s6::types::StreamKind;

use crate::types::{ContentHashSet, LocalActionId};

/// `kForYouStreamKey`: the datastore key of the For You stream.
pub const FOR_YOU_STREAM_KEY: &str = "i";
/// `kFollowStreamKey`: the datastore key of the Following stream.
pub const FOLLOW_STREAM_KEY: &str = "w";

/// `FeedStore::kCurrentStreamSchemaVersion`, from `feed_store.h`. That header is
/// in no crate, so the value is copied here.
pub const CURRENT_STREAM_SCHEMA_VERSION: i32 = 1;

/// `StreamKey(const StreamType&)`: the string version of a stream type, for
/// datastore keys.
///
/// # Panics
///
/// Only the For You stream has a key. Any other stream type is `NOTREACHED()`
/// in the C++, which stops the process.
pub fn stream_key(stream_type: &StreamType) -> String {
    if stream_type.is_for_you() {
        return FOR_YOU_STREAM_KEY.to_string();
    }
    panic!("StreamKey: only the For You stream has a key");
}

/// `StreamPrefix(feed::StreamKind)`.
///
/// # Panics
///
/// `kUnknown` is `NOTREACHED()` in the C++, which stops the process.
pub fn stream_prefix(stream_kind: StreamKind) -> &'static str {
    match stream_kind {
        StreamKind::ForYou => FOR_YOU_STREAM_KEY,
        StreamKind::Unknown => panic!("StreamPrefix: the unknown stream kind has no prefix"),
    }
}

/// `StreamTypeFromKey`: the stream type of a datastore key. An unknown key
/// gives the unknown stream type.
pub fn stream_type_from_key(id: &str) -> StreamType {
    if id == FOR_YOU_STREAM_KEY {
        return StreamType::new(StreamKind::ForYou);
    }
    StreamType::default()
}

/// `ToTimestampMillis`: the null time is 0.
pub fn to_timestamp_millis(t: Time) -> i64 {
    if t.is_null() {
        return 0;
    }
    (t - Time::UNIX_EPOCH).in_millis()
}

/// `FromTimestampMillis`.
pub fn from_timestamp_millis(millis: i64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_millis(millis)
}

/// `ToTimestampNanos`: the null time is 0. Nanoseconds are micros times 1000,
/// saturated as in `base::TimeDelta::InNanoseconds()`.
pub fn to_timestamp_nanos(t: Time) -> i64 {
    if t.is_null() {
        return 0;
    }
    (t - Time::UNIX_EPOCH).in_micros().saturating_mul(1000)
}

/// `FromTimestampMicros`.
pub fn from_timestamp_micros(micros: i64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// `SetLastAddedTime`.
pub fn set_last_added_time(t: Time, data: &mut StreamData) {
    data.last_added_time_millis = to_timestamp_millis(t);
}

/// `GetLastAddedTime`.
pub fn get_last_added_time(data: &StreamData) -> Time {
    from_timestamp_millis(data.last_added_time_millis)
}

/// `GetSessionIdExpiryTime`. The expiry time is since the Windows epoch.
pub fn get_session_id_expiry_time(metadata: &Metadata) -> Time {
    Time::from_origin(TimeDelta::from_millis(metadata.session_id().expiry_time_ms))
}

/// `SetSessionId`.
pub fn set_session_id(metadata: &mut Metadata, token: String, expiry_time: Time) {
    let session_id = metadata
        .session_id
        .get_or_insert_with(Metadata_SessionID::default);
    session_id.token = token;
    session_id.expiry_time_ms = expiry_time.since_origin().in_millis();
}

/// `SetContentLifetime`.
pub fn set_content_lifetime(
    metadata: &mut Metadata,
    stream_type: &StreamType,
    content_lifetime: Metadata_StreamMetadata_ContentLifetime,
) {
    let stream_metadata = metadata_for_stream(metadata, stream_type);
    stream_metadata.content_lifetime = Some(content_lifetime);
}

/// `MaybeUpdateSessionId`. `now` is `base::Time::Now()` in the C++. The new
/// session ID expires after `Config::session_id_max_age`, and an empty token
/// expires at the null time.
pub fn maybe_update_session_id(metadata: &mut Metadata, token: Option<String>, now: Time) {
    let Some(token) = token else {
        return;
    };
    if metadata.session_id().token == token {
        return;
    }
    let expiry_time = if token.is_empty() {
        Time::default()
    } else {
        now + get_feed_config().session_id_max_age
    };
    set_session_id(metadata, token, expiry_time);
}

/// `MaybeUpdateConsistencyToken`: a copy of `metadata` with the new token, when
/// the token is present and differs from the stored one.
pub fn maybe_update_consistency_token(
    metadata: &Metadata,
    token: &ConsistencyToken,
) -> Option<Metadata> {
    if let Some(new_token) = &token.token {
        if metadata.consistency_token != *new_token {
            let mut metadata_copy = metadata.clone();
            metadata_copy.consistency_token = new_token.clone();
            return Some(metadata_copy);
        }
    }
    None
}

/// `GetNextActionId`: never returns 0, which is the invalid ID.
pub fn get_next_action_id(metadata: &mut Metadata) -> LocalActionId {
    let mut id = metadata.next_action_id as u32;
    // Never use 0, as that's an invalid LocalActionId.
    if id == 0 {
        id = id.wrapping_add(1);
    }
    metadata.next_action_id = id.wrapping_add(1) as i32;
    LocalActionId::from_unsafe_value(id)
}

/// `FindMetadataForStream`: the metadata of the stream, if it has any.
pub fn find_metadata_for_stream<'a>(
    metadata: &'a Metadata,
    stream_type: &StreamType,
) -> Option<&'a Metadata_StreamMetadata> {
    let key = stream_key(stream_type);
    metadata
        .stream_metadata
        .iter()
        .find(|sm| sm.stream_key == key)
}

/// `MetadataForStream`: the metadata of the stream. A new entry is added when
/// the stream has none.
pub fn metadata_for_stream<'a>(
    metadata: &'a mut Metadata,
    stream_type: &StreamType,
) -> &'a mut Metadata_StreamMetadata {
    let key = stream_key(stream_type);
    let index = metadata
        .stream_metadata
        .iter()
        .position(|sm| sm.stream_key == key);
    let index = match index {
        Some(index) => index,
        None => {
            metadata.stream_metadata.push(Metadata_StreamMetadata {
                stream_key: key,
                ..Default::default()
            });
            metadata.stream_metadata.len() - 1
        }
    };
    // The index is either an existing entry or the one just pushed.
    &mut metadata.stream_metadata[index]
}

/// `SetStreamViewContentHashes(Metadata&, ...)`: replaces the view content
/// hashes of the stream, in place.
pub fn set_stream_view_content_hashes_in_place(
    metadata: &mut Metadata,
    stream_type: &StreamType,
    content_hashes: &ContentHashSet,
) {
    let stream_metadata = metadata_for_stream(metadata, stream_type);
    stream_metadata.view_content_hashes.clear();
    stream_metadata
        .view_content_hashes
        .extend(content_hashes.original_hashes().iter().cloned());
}

/// `IsKnownStale`.
pub fn is_known_stale(metadata: &Metadata, stream_type: &StreamType) -> bool {
    find_metadata_for_stream(metadata, stream_type)
        .map(|sm| sm.is_known_stale)
        .unwrap_or(false)
}

/// `GetLastFetchTime`. A stream with no metadata has the null time.
pub fn get_last_fetch_time(metadata: &Metadata, stream_type: &StreamType) -> Time {
    find_metadata_for_stream(metadata, stream_type)
        .map(|sm| from_timestamp_millis(sm.last_fetch_time_millis))
        .unwrap_or_default()
}

/// `SetLastFetchTime`.
pub fn set_last_fetch_time(metadata: &mut Metadata, stream_type: &StreamType, fetch_time: Time) {
    let stream_metadata = metadata_for_stream(metadata, stream_type);
    stream_metadata.last_fetch_time_millis = to_timestamp_millis(fetch_time);
}

/// `MakeMetadata(gaia)`: the metadata of a new store.
pub fn make_metadata(gaia: &str) -> Metadata {
    Metadata {
        stream_schema_version: CURRENT_STREAM_SCHEMA_VERSION,
        gaia: gaia.to_string(),
        ..Default::default()
    }
}

/// `CreateDocView(docid, timestamp)`. The C++ default timestamp is
/// `base::Time::Now()`, which the caller gives here.
pub fn create_doc_view(docid: u64, timestamp: Time) -> DocView {
    DocView {
        docid,
        view_time_millis: to_timestamp_millis(timestamp),
        ..Default::default()
    }
}

/// `SetStreamViewContentHashes(const Metadata&, ...)`: a copy of `metadata`
/// with the new view content hashes, or `None` when they are unchanged.
pub fn set_stream_view_content_hashes(
    metadata: &Metadata,
    stream_type: &StreamType,
    content_hashes: &ContentHashSet,
) -> Option<Metadata> {
    if get_view_content_ids(metadata, stream_type) == *content_hashes {
        return None;
    }
    let mut result = metadata.clone();
    set_stream_view_content_hashes_in_place(&mut result, stream_type, content_hashes);
    Some(result)
}

/// `GetContentIds(const StreamData&)`: the content hashes of the stream data.
pub fn get_content_ids(stream_data: &StreamData) -> ContentHashSet {
    ContentHashSet::new(stream_data.content_hashes.clone())
}

/// `GetViewContentIds`: the view content hashes of the stream. Empty when the
/// stream has no metadata.
pub fn get_view_content_ids(metadata: &Metadata, stream_type: &StreamType) -> ContentHashSet {
    match find_metadata_for_stream(metadata, stream_type) {
        Some(stream_metadata) => ContentHashSet::new(stream_metadata.view_content_hashes.clone()),
        None => ContentHashSet::default(),
    }
}

/// `SetLastServerResponseTime`.
pub fn set_last_server_response_time(
    metadata: &mut Metadata,
    stream_type: &StreamType,
    server_time: Time,
) {
    let stream_metadata = metadata_for_stream(metadata, stream_type);
    stream_metadata.last_server_response_time_millis = to_timestamp_millis(server_time);
}

/// `ContentHashFromPrefetchMetadata`: the persistent hash of the URI.
pub fn content_hash_from_prefetch_metadata(prefetch_metadata: &PrefetchMetadata) -> i32 {
    persistent_hash(prefetch_metadata.uri().as_bytes()) as i32
}

/// `GetViewedContentHashes`: the viewed hashes of the stream, sorted and
/// without duplicates. Empty when the stream has no metadata.
pub fn get_viewed_content_hashes(metadata: &Metadata, stream_type: &StreamType) -> BTreeSet<u32> {
    match find_metadata_for_stream(metadata, stream_type) {
        Some(stream_metadata) => stream_metadata
            .viewed_content_hashes
            .iter()
            .copied()
            .collect(),
        None => BTreeSet::new(),
    }
}

/// `base::PersistentHash` of `base/hash/hash.cc`: SuperFastHash, from
/// `base/third_party/superfasthash`. The value is stored on disk, so it must
/// not change.
fn persistent_hash(data: &[u8]) -> u32 {
    fn get16(data: &[u8], at: usize) -> u32 {
        let lo = u32::from(data.get(at).copied().unwrap_or(0));
        let hi = u32::from(data.get(at + 1).copied().unwrap_or(0));
        (hi << 8).wrapping_add(lo)
    }
    // A signed char is sign-extended to 32 bits, as in the C code.
    fn signed_byte(data: &[u8], at: usize) -> u32 {
        i32::from(data.get(at).copied().unwrap_or(0) as i8) as u32
    }

    let len = data.len();
    if len == 0 {
        return 0;
    }
    let mut hash = len as u32;
    let rem = len & 3;
    let blocks = len >> 2;

    // Main loop.
    for block in 0..blocks {
        let at = block * 4;
        hash = hash.wrapping_add(get16(data, at));
        let tmp = (get16(data, at + 2) << 11) ^ hash;
        hash = (hash << 16) ^ tmp;
        hash = hash.wrapping_add(hash >> 11);
    }

    // Handle end cases.
    let at = blocks * 4;
    match rem {
        3 => {
            hash = hash.wrapping_add(get16(data, at));
            hash ^= hash << 16;
            hash ^= signed_byte(data, at + 2) << 18;
            hash = hash.wrapping_add(hash >> 11);
        }
        2 => {
            hash = hash.wrapping_add(get16(data, at));
            hash ^= hash << 11;
            hash = hash.wrapping_add(hash >> 17);
        }
        1 => {
            hash = hash.wrapping_add(signed_byte(data, at));
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }

    // Force "avalanching" of final 127 bits.
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash = hash.wrapping_add(hash >> 6);
    hash
}

#[cfg(test)]
#[path = "feedstore_util_tests.rs"]
mod tests;
