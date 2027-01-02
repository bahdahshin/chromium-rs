// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/background_fetch/storage/database_helpers.{h,cc}`.

use third_party_blink_s3::service_worker_status_code::ServiceWorkerStatusCode;
use third_party_blink_s3::storage_key::{StorageKey, StorageKeyEnv};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

use super::proto::{
    BackgroundFetchMetadata, ProtoBackgroundFetchFailureReason, ProtoBackgroundFetchResult,
};
use crate::background_fetch::types::{
    BackgroundFetchFailureReason, BackgroundFetchRegistrationData, BackgroundFetchResult,
};

/// `background_fetch::kSeparator`. Registration developer ids may contain it.
pub const SEPARATOR: &str = "_";

/// `kActiveRegistrationUniqueIdKeyPrefix`.
pub const ACTIVE_REGISTRATION_UNIQUE_ID_KEY_PREFIX: &str = "bgfetch_active_registration_unique_id_";
/// `kRegistrationKeyPrefix`.
pub const REGISTRATION_KEY_PREFIX: &str = "bgfetch_registration_";
/// `kUIOptionsKeyPrefix`.
pub const UI_OPTIONS_KEY_PREFIX: &str = "bgfetch_ui_options_";
/// `kPendingRequestKeyPrefix`.
pub const PENDING_REQUEST_KEY_PREFIX: &str = "bgfetch_pending_request_";
/// `kActiveRequestKeyPrefix`.
pub const ACTIVE_REQUEST_KEY_PREFIX: &str = "bgfetch_active_request_";
/// `kCompletedRequestKeyPrefix`.
pub const COMPLETED_REQUEST_KEY_PREFIX: &str = "bgfetch_completed_request_";
/// `kStorageVersionKeyPrefix`.
pub const STORAGE_VERSION_KEY_PREFIX: &str = "bgfetch_storage_version_";

/// `ActiveRegistrationUniqueIdKey(developer_id)`.
pub fn active_registration_unique_id_key(developer_id: &[u8]) -> Vec<u8> {
    concat(&[
        ACTIVE_REGISTRATION_UNIQUE_ID_KEY_PREFIX.as_bytes(),
        developer_id,
    ])
}

/// `RegistrationKey(unique_id)`.
pub fn registration_key(unique_id: &[u8]) -> Vec<u8> {
    concat(&[REGISTRATION_KEY_PREFIX.as_bytes(), unique_id])
}

/// `UIOptionsKey(unique_id)`.
pub fn ui_options_key(unique_id: &[u8]) -> Vec<u8> {
    concat(&[UI_OPTIONS_KEY_PREFIX.as_bytes(), unique_id])
}

/// `PendingRequestKeyPrefix(unique_id)`.
pub fn pending_request_key_prefix(unique_id: &[u8]) -> Vec<u8> {
    concat(&[
        PENDING_REQUEST_KEY_PREFIX.as_bytes(),
        unique_id,
        SEPARATOR.as_bytes(),
    ])
}

/// `PendingRequestKey(unique_id, request_index)`.
pub fn pending_request_key(unique_id: &[u8], request_index: i32) -> Vec<u8> {
    concat(&[
        &pending_request_key_prefix(unique_id),
        request_index.to_string().as_bytes(),
    ])
}

/// `ActiveRequestKeyPrefix(unique_id)`.
pub fn active_request_key_prefix(unique_id: &[u8]) -> Vec<u8> {
    concat(&[
        ACTIVE_REQUEST_KEY_PREFIX.as_bytes(),
        unique_id,
        SEPARATOR.as_bytes(),
    ])
}

/// `ActiveRequestKey(unique_id, request_index)`.
pub fn active_request_key(unique_id: &[u8], request_index: i32) -> Vec<u8> {
    concat(&[
        &active_request_key_prefix(unique_id),
        request_index.to_string().as_bytes(),
    ])
}

/// `CompletedRequestKeyPrefix(unique_id)`.
pub fn completed_request_key_prefix(unique_id: &[u8]) -> Vec<u8> {
    concat(&[
        COMPLETED_REQUEST_KEY_PREFIX.as_bytes(),
        unique_id,
        SEPARATOR.as_bytes(),
    ])
}

/// `CompletedRequestKey(unique_id, request_index)`.
pub fn completed_request_key(unique_id: &[u8], request_index: i32) -> Vec<u8> {
    concat(&[
        &completed_request_key_prefix(unique_id),
        request_index.to_string().as_bytes(),
    ])
}

/// `StorageVersionKey(unique_id)`.
pub fn storage_version_key(unique_id: &[u8]) -> Vec<u8> {
    concat(&[STORAGE_VERSION_KEY_PREFIX.as_bytes(), unique_id])
}

fn concat(parts: &[&[u8]]) -> Vec<u8> {
    parts.iter().flat_map(|part| part.iter().copied()).collect()
}

/// `background_fetch::DatabaseStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatabaseStatus {
    Ok,
    Failed,
    NotFound,
}

/// `ToDatabaseStatus(status)`.
pub fn to_database_status(status: ServiceWorkerStatusCode) -> DatabaseStatus {
    match status {
        ServiceWorkerStatusCode::Ok => DatabaseStatus::Ok,
        // kErrorFailed is for invalid arguments (e.g. empty key) or database
        // errors. kErrorAbort is for unexpected failures, e.g. because shutdown
        // is in progress. kErrorStorageDisconnected is for the Storage Service
        // disconnection. BackgroundFetchDataManager handles these the same way.
        ServiceWorkerStatusCode::ErrorFailed
        | ServiceWorkerStatusCode::ErrorAbort
        | ServiceWorkerStatusCode::ErrorStorageDisconnected
        | ServiceWorkerStatusCode::ErrorStorageDataCorrupted => DatabaseStatus::Failed,
        // This can also happen for writes, if the ServiceWorkerRegistration has
        // been deleted.
        ServiceWorkerStatusCode::ErrorNotFound => DatabaseStatus::NotFound,
        ServiceWorkerStatusCode::ErrorStartWorkerFailed
        | ServiceWorkerStatusCode::ErrorProcessNotFound
        | ServiceWorkerStatusCode::ErrorExists
        | ServiceWorkerStatusCode::ErrorInstallWorkerFailed
        | ServiceWorkerStatusCode::ErrorActivateWorkerFailed
        | ServiceWorkerStatusCode::ErrorIpcFailed
        | ServiceWorkerStatusCode::ErrorNetwork
        | ServiceWorkerStatusCode::ErrorSecurity
        | ServiceWorkerStatusCode::ErrorEventWaitUntilRejected
        | ServiceWorkerStatusCode::ErrorState
        | ServiceWorkerStatusCode::ErrorTimeout
        | ServiceWorkerStatusCode::ErrorScriptEvaluateFailed
        | ServiceWorkerStatusCode::ErrorDiskCache
        | ServiceWorkerStatusCode::ErrorRedundant
        | ServiceWorkerStatusCode::ErrorDisallowed
        | ServiceWorkerStatusCode::ErrorInvalidArguments => DatabaseStatus::Failed,
    }
}

/// `ToBackgroundFetchRegistration(metadata_proto, registration_data)`.
///
/// Returns false when the failure reason cannot be converted. The fields
/// before it are written either way, as in the C++.
pub fn to_background_fetch_registration(
    metadata_proto: &BackgroundFetchMetadata,
    registration_data: &mut BackgroundFetchRegistrationData,
) -> bool {
    let registration_proto = &metadata_proto.registration;

    registration_data.developer_id = registration_proto.developer_id.clone();
    registration_data.upload_total = registration_proto.upload_total;
    registration_data.uploaded = registration_proto.uploaded;
    registration_data.download_total = registration_proto.download_total;
    registration_data.downloaded = registration_proto.downloaded;
    registration_data.result = match registration_proto.result {
        ProtoBackgroundFetchResult::Unset => BackgroundFetchResult::UNSET,
        ProtoBackgroundFetchResult::Failure => BackgroundFetchResult::FAILURE,
        ProtoBackgroundFetchResult::Success => BackgroundFetchResult::SUCCESS,
    };

    mojo_failure_reason_from_registration_proto(
        registration_proto.failure_reason,
        &mut registration_data.failure_reason,
    )
}

/// `GetMetadataStorageKey(metadata_proto)`.
///
/// The C++ reads the globals of the storage key code (URL parser, public
/// suffix list and feature flags); they are passed in as `env`.
pub fn get_metadata_storage_key<D: UrlFunctions>(
    env: &StorageKeyEnv<'_, D>,
    metadata_proto: &BackgroundFetchMetadata,
) -> StorageKey {
    if let Some(serialized) = &metadata_proto.storage_key {
        if let Some(storage_key) = StorageKey::deserialize(env, serialized) {
            return storage_key;
        }
    }

    // Fall back to the deprecated `origin` field.
    if let Some(origin) = &metadata_proto.origin {
        let gurl: GURL = url_parse_s1::gurl(origin);
        let origin = Origin::create(env.deps, &gurl);
        return StorageKey::create_first_party(env, &origin);
    }

    // If neither field is set, the best we can do is an opaque StorageKey.
    StorageKey::default()
}

/// `MojoFailureReasonFromRegistrationProto(proto_failure_reason, failure_reason)`.
///
/// Returns false, and leaves `failure_reason` as it is, when the value has no
/// mojom counterpart.
pub fn mojo_failure_reason_from_registration_proto(
    proto_failure_reason: ProtoBackgroundFetchFailureReason,
    failure_reason: &mut BackgroundFetchFailureReason,
) -> bool {
    *failure_reason = match proto_failure_reason {
        ProtoBackgroundFetchFailureReason::None => BackgroundFetchFailureReason::NONE,
        ProtoBackgroundFetchFailureReason::CancelledFromUi => {
            BackgroundFetchFailureReason::CANCELLED_FROM_UI
        }
        ProtoBackgroundFetchFailureReason::CancelledByDeveloper => {
            BackgroundFetchFailureReason::CANCELLED_BY_DEVELOPER
        }
        ProtoBackgroundFetchFailureReason::ServiceWorkerUnavailable => {
            BackgroundFetchFailureReason::SERVICE_WORKER_UNAVAILABLE
        }
        ProtoBackgroundFetchFailureReason::QuotaExceeded => {
            BackgroundFetchFailureReason::QUOTA_EXCEEDED
        }
        ProtoBackgroundFetchFailureReason::DownloadTotalExceeded => {
            BackgroundFetchFailureReason::DOWNLOAD_TOTAL_EXCEEDED
        }
        ProtoBackgroundFetchFailureReason::FetchError => BackgroundFetchFailureReason::FETCH_ERROR,
        ProtoBackgroundFetchFailureReason::BadStatus => BackgroundFetchFailureReason::BAD_STATUS,
    };
    true
}

/// `MakeCacheUrlUnique(url, unique_id, request_index)`: appends the unique id
/// and the request index to the query, so that Cache Storage sees unique URLs.
pub fn make_cache_url_unique<D: UrlFunctions>(
    deps: &D,
    url: &GURL,
    unique_id: &[u8],
    request_index: usize,
) -> GURL {
    let query = concat(&[url.query(), unique_id, request_index.to_string().as_bytes()]);
    let mut replacements = url_s1::url_canon::Replacements::<u8>::new(
        url.spec(),
        url.parsed_for_possibly_invalid_spec(),
    );
    replacements.set_query_str(&query);
    url.replace_components(deps, &replacements)
}

/// `RemoveUniqueParamFromCacheURL(url, unique_id)`.
///
/// The query is split at every occurrence of `unique_id`, keeping empty
/// pieces out. One piece leaves no query; two pieces keep the first one. Any
/// other number of pieces is a `NOTREACHED` in the C++, and here the query is
/// left as it is.
pub fn remove_unique_param_from_cache_url<D: UrlFunctions>(
    deps: &D,
    url: &GURL,
    unique_id: &[u8],
) -> GURL {
    let pieces = split_on_substring_non_empty(url.query(), unique_id);
    let mut replacements = url_s1::url_canon::Replacements::<u8>::new(
        url.spec(),
        url.parsed_for_possibly_invalid_spec(),
    );
    match pieces.len() {
        1 => replacements.clear_query(),
        2 => {
            if let Some(first) = pieces.first() {
                replacements.set_query_str(first);
            }
        }
        _ => {
            // NOTREACHED() in the C++.
            return url.clone();
        }
    }
    url.replace_components(deps, &replacements)
}

/// `base::SplitStringPieceUsingSubstr(text, delimiter, KEEP_WHITESPACE,
/// SPLIT_WANT_NONEMPTY)`.
fn split_on_substring_non_empty<'a>(text: &'a [u8], delimiter: &[u8]) -> Vec<&'a [u8]> {
    let mut pieces = Vec::new();
    if delimiter.is_empty() {
        // `SplitStringUsingSubstrT` returns the input as one piece when the
        // delimiter is empty, even if the input is empty too: the non-empty
        // filter is not applied on this path.
        pieces.push(text);
        return pieces;
    }
    let mut start = 0usize;
    let mut i = 0usize;
    while i + delimiter.len() <= text.len() {
        if text.get(i..i + delimiter.len()) == Some(delimiter) {
            if let Some(piece) = text.get(start..i) {
                if !piece.is_empty() {
                    pieces.push(piece);
                }
            }
            i += delimiter.len();
            start = i;
        } else {
            i += 1;
        }
    }
    if let Some(piece) = text.get(start..) {
        if !piece.is_empty() {
            pieces.push(piece);
        }
    }
    pieces
}

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;
    use net_base_s1::registry_controlled_domain::RuleList;
    use url_parse_s1::Url;
    use url_s2::gurl::GURL;

    use super::*;

    const EXAMPLE_UNIQUE_ID: &str = "7e57ab1e-c0de-a150-ca75-1e75f005ba11";

    fn url(text: &str) -> GURL {
        GURL::from_bytes(&Url::default(), text.as_bytes())
    }

    fn cache_url_round_trip(text: &str) -> bool {
        let deps = Url::default();
        let gurl = url(text);
        let unique = make_cache_url_unique(&deps, &gurl, EXAMPLE_UNIQUE_ID.as_bytes(), 0);
        let round_trip =
            remove_unique_param_from_cache_url(&deps, &unique, EXAMPLE_UNIQUE_ID.as_bytes());
        round_trip == gurl
    }

    #[test]
    fn cache_url_round_trip_test() {
        assert!(cache_url_round_trip("https://example.com"));
        assert!(cache_url_round_trip("https://example.com/"));
        assert!(cache_url_round_trip("https://example.com?a=b"));
        assert!(cache_url_round_trip("https://example.com?a=b&c=d"));
        assert!(cache_url_round_trip("https://example.com/path"));
        assert!(cache_url_round_trip("https://example.com/path/"));
        assert!(cache_url_round_trip("https://example.com/path1/path2"));
        assert!(cache_url_round_trip("https://example.com/path?a=b&c=d"));
        assert!(cache_url_round_trip("https://example.com/path/?a=b&c=d"));
    }

    #[test]
    fn empty_unique_id_keeps_the_query_as_one_piece() {
        // With an empty delimiter the query is one piece, so it is cleared.
        let deps = Url::default();
        let with_query = url("https://example.com?a=b");
        assert_eq!(
            remove_unique_param_from_cache_url(&deps, &with_query, b""),
            url("https://example.com/")
        );
    }

    #[test]
    fn keys_have_the_schema_prefixes() {
        assert_eq!(registration_key(b"id"), b"bgfetch_registration_id".to_vec());
        assert_eq!(
            pending_request_key(b"id", 3),
            b"bgfetch_pending_request_id_3".to_vec()
        );
        assert_eq!(
            completed_request_key(b"id", 0),
            b"bgfetch_completed_request_id_0".to_vec()
        );
        assert_eq!(
            active_registration_unique_id_key(b"dev"),
            b"bgfetch_active_registration_unique_id_dev".to_vec()
        );
    }

    #[test]
    fn get_metadata_storage_key_from_storage_key() {
        let deps = Url::default();
        let graph = RuleList::new(&[], &[]);
        let features = FeatureList::default();
        let env = StorageKeyEnv {
            deps: &deps,
            graph: &graph,
            features: &features,
        };
        let key = StorageKey::create_from_string_for_testing(&env, "http://example.com");
        let metadata = BackgroundFetchMetadata {
            storage_key: Some(key.serialize(&env)),
            ..Default::default()
        };
        assert_eq!(
            get_metadata_storage_key(&env, &metadata).serialize(&env),
            key.serialize(&env)
        );
    }

    #[test]
    fn get_metadata_storage_key_from_origin() {
        let deps = Url::default();
        let graph = RuleList::new(&[], &[]);
        let features = FeatureList::default();
        let env = StorageKeyEnv {
            deps: &deps,
            graph: &graph,
            features: &features,
        };
        let origin = Origin::create(&deps, &url("http://example.com"));
        let key = StorageKey::create_first_party(&env, &origin);
        let metadata = BackgroundFetchMetadata {
            origin: Some(String::from_utf8_lossy(&origin.serialize()).into_owned()),
            ..Default::default()
        };
        assert_eq!(
            get_metadata_storage_key(&env, &metadata).serialize(&env),
            key.serialize(&env)
        );
    }

    #[test]
    fn get_metadata_storage_key_no_data() {
        let deps = Url::default();
        let graph = RuleList::new(&[], &[]);
        let features = FeatureList::default();
        let env = StorageKeyEnv {
            deps: &deps,
            graph: &graph,
            features: &features,
        };
        let metadata = BackgroundFetchMetadata::default();
        assert!(get_metadata_storage_key(&env, &metadata).origin().opaque());
    }
}
