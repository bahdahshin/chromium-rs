// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `services/network` (slice 5).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/network/pending_callback_chain.{h,cc}` (module
//!   `pending_callback_chain`)
//! - `services/network/public/cpp/fetch_retry_options.{h,cc}` (module
//!   `public::cpp::fetch_retry_options`)
//! - `services/network/public/cpp/http_request_headers_update_params.{h,cc}`
//!   (module `public::cpp::http_request_headers_update_params`)
//! - `services/network/public/cpp/optional_trust_token_params.{h,cc}` (module
//!   `public::cpp::optional_trust_token_params`)
//! - `services/network/public/cpp/session_cookie_delete_predicate.h` (module
//!   `public::cpp::session_cookie_delete_predicate`)
//! - `services/network/public/cpp/permissions_policy/client_hints_permissions_policy_mapping.h`
//!   (module `public::cpp::permissions_policy::client_hints_permissions_policy_mapping`)
//! - `services/network/public/cpp/permissions_policy/fenced_frame_permissions_policies.h`
//!   (module `public::cpp::permissions_policy::fenced_frame_permissions_policies`)
//! - `services/network/public/cpp/permissions_policy/permissions_policy_features_bitset.{h,cc}`
//!   (module `public::cpp::permissions_policy::permissions_policy_features_bitset`)
//! - `services/network/shared_dictionary/shared_dictionary_disk_cache.{h,cc}`
//!   (module `shared_dictionary::shared_dictionary_disk_cache`)
//! - `services/network/shared_dictionary/shared_dictionary_writer_on_disk.{h,cc}`
//!   (module `shared_dictionary::shared_dictionary_writer_on_disk`)
//! - `services/network/shared_dictionary/shared_dictionary_document_request_metadata_result.h`
//!   (module `shared_dictionary::shared_dictionary_document_request_metadata_result`)
//! - `services/network/shared_dictionary/shared_dictionary_storage_result.h`
//!   (module `shared_dictionary::shared_dictionary_storage_result`)
//! - `services/network/trust_tokens/trust_token_key_filtering.{h,cc}` (module
//!   `trust_tokens::trust_token_key_filtering`)
//! - `services/network/web_bundle/web_bundle_chunked_buffer.{h,cc}` (module
//!   `web_bundle::web_bundle_chunked_buffer`)
//! - `services/network/websocket_throttler.{h,cc}` (module `websocket_throttler`)
//! - `services/video_capture/public/cpp/features.{h,cc}` (module
//!   `video_capture::public::cpp::features`, empty on Linux, see below)
//! - `services/media_session/public/cpp/features.{h,cc}` (module
//!   `media_session::public::cpp::features`)
//! - `services/cert_verifier/public/cpp/component_data_type.h` (module
//!   `cert_verifier::public::cpp::component_data_type`)
//! - `services/service_manager/service_process_host.h` (module
//!   `service_manager::service_process_host`)
//! - `services/preferences/tracked/pref_hash_store_transaction.h` (module
//!   `preferences::tracked::pref_hash_store_transaction`)
//! - `services/tracing/public/cpp/perfetto/trace_packet_tokenizer.{h,cc}`
//!   (module `tracing::public::cpp::perfetto::trace_packet_tokenizer`)
//!
//! Every function of these files is ported, except the ones in "Not ported".
//!
//! ## Not ported
//!
//! - `services/video_capture/public/cpp/features.{h,cc}` only defines
//!   `kWinCameraMonitoringInVideoCaptureService`, under `BUILDFLAG(IS_WIN)`.
//!   The module is empty on Linux and ChromeOS. The feature is not ported.
//! - The Android parameter `ApplicationStatusListenerGetter` of
//!   `SharedDictionaryDiskCache::Initialize` and `CreateCacheBackend`. The type
//!   is not in the tree.
//! - `SharedDictionaryDiskCache::CreateCacheBackend` has no separate method.
//!   Its body is the default of `SharedDictionaryDiskCache::new`.
//! - `services/preferences/tracked/pref_hash_store_transaction.h`: the trait
//!   `PrefHashStoreTransaction` and its methods are declared in
//!   `services-preferences-tracked-1`. This module re-exports the trait and does
//!   not repeat the methods, so the rows of the methods are `missing`.
//! - The `perfetto::TracePacket` class and the protozero headers are not in the
//!   tree. `trace_packet_tokenizer::TracePacket` is a stand-in that keeps the
//!   slices. See "Differences from the C++".
//!
//! ## Tests not ported
//!
//! `shared_dictionary_disk_cache_unittest.cc` has 23 tests. These are not
//! ported:
//! - `CreateEntry`, `CreateEntryWhileInitializing`, `OpenEntrySuccess` and
//!   `CreateWriteOpenReadDeleteReopen` need a disk cache backend that stores
//!   entries. The simple cache backend is not implemented in the tree.
//! - `CreateEntryCorruptedFailure`, `CreateEntryWhileInitializingCorruptedFailure`,
//!   `OpenEntryCorruptedFailure`, `OpenEntryCorruptedFailureWhileInitializing`,
//!   `ClearAllCorruptedFailureWhileInitializing`: these need a corrupted index
//!   file and a directory that cannot be recreated, on a real file system.
//!
//! The other 14 tests are ported. Five of them are adapted: the C++ tests
//! `DoomEntryCorruptedFailure`, `DoomEntryCorruptedFailureWhileInitializing`,
//! `ClearAllCorruptedFailure`, `CreateIteratorCorruptedFailure` and
//! `CreateIteratorCorruptedFailureWhileInitializing` are ported with a backend
//! creation that fails, in place of the corrupted directory. The fake backend
//! has no entries, so `OpenNonExistentEntryFailure` checks `ERR_FAILED`.
//!
//! `shared_dictionary_writer_on_disk_unittest.cc` has 13 tests, all ported
//! with a scripted backend and entry.
//!
//! `trace_packet_tokenizer_unittest.cc` has 4 tests. They are ported as
//! `basic`, `partial_parse`, `multiple_packets` and `fragmentation`. The C++
//! tests build their input with the perfetto protocol buffers, which are not in
//! the tree. Here the input is built by a small encoder that writes the
//! protobuf wire format of field 1, and the encoder is not compared with the
//! protobuf library. `varint_rules` is an extra test.
//!
//! ## Differences from the C++
//!
//! - Time and randomness are passed in. `retain_soonest_to_expire_trust_token_keys`
//!   takes `now`, and the throttler takes `&dyn Random` where C++ uses
//!   `base::RandInt`. There is no global clock.
//! - `WebSocketThrottler` has no timer. The caller calls `on_timer` every
//!   `THROTTLING_PERIOD`, and checks `throttling_period_timer_is_running` to
//!   know whether to start the timer. C++ uses a `RepeatingTimer`.
//! - `WebSocketPerProcessThrottler::IsClean` is ported as in C++: it checks
//!   `num_previous_succeeded_connections` twice and never checks
//!   `num_previous_failed_connections`. See `websocket_throttler::tests`.
//! - `PendingConnection` holds a `Weak` of the throttler, where C++ holds a
//!   `base::WeakPtr`. Dropping it after the throttler is gone does nothing.
//! - Mojo `DataSource` is the trait `DataPipeDataSource`, since the mojo
//!   data pipe type is not in the tree. `MOJO_RESULT_OUT_OF_RANGE` is 11, as in
//!   `mojo/public/c/system/types.h`.
//! - `Chunk::begin()` and `Chunk::end()` return the bytes of the chunk. The
//!   Rust method `Chunk::data` returns them as a slice.
//! - `OptionalTrustTokenParams` owns a `Box<TrustTokenParams>`. `value()` and
//!   `as_ptr()` panic when empty, as the C++ `CHECK` does. The C++ copy
//!   constructor and `operator==` are the `Clone` and `PartialEq` derives.
//! - `HttpRequestHeadersUpdateParams` works on bytes. Its merge in chain does
//!   not check for self-assignment, because Rust does not allow an aliasing
//!   `&mut` and `&`.
//! - `FENCED_FRAME_ALLOWED_FEATURES` is an empty slice. The C++ header declares
//!   it without a value.
//! - The C++ `ComponentDataType` has `kPKIMetadata` and `kMtcMetadata` only
//!   under build flags that are not in the tree. The Rust enum has all three
//!   values. `ComponentDataTypeSet` is a `BTreeSet`, since there is no
//!   `EnumSet` in the tree.
//! - `PrefHashStoreTransaction` is defined in `services-preferences-tracked-1`.
//!   This module re-exports it.
//! - The `kBeforeInitialize` case of `SharedDictionaryDiskCache` and
//!   `SharedDictionaryWriterOnDisk` has a `debug_assert_ne!`, and then runs as
//!   the `kInitializing` case does. The C++ `NOTREACHED()` is in the same
//!   place.
//! - `SharedDictionaryDiskCache` and its writer are used through
//!   `Rc<SharedDictionaryDiskCache>`. The writer holds a `Weak` of the cache.
//!   If the cache is gone when the writer initializes, the write fails with
//!   `kErrorCreateEntryFailed`.
//! - The writer keeps itself alive while a disk cache callback is pending, as
//!   the C++ `base::BindOnce` with `this` does. The Rust callbacks hold a clone
//!   of the writer's state, and the writer is aborted when the last of them and
//!   the handle are gone.
//! - The writer's `Result` enum is `WriterResult`, so that it does not hide the
//!   standard `Result`.
//! - The writer's hash needs a `Primitives` value, and its UMA histogram a
//!   `Histograms` value. Both are passed to `SharedDictionaryWriterOnDisk::new`.
//! - The `services/media_session` features are enabled by default on every
//!   platform except Android. The ChromeOS-only features `kAudioFocusEnforcement`
//!   and `kAudioFocusSessionGrouping` are disabled by default here, as on Linux.
//!   The Rust constants are not built for ChromeOS.
//!
//! Lint: the crate uses `#![deny(clippy::indexing_slicing, clippy::unwrap_used,
//! clippy::expect_used)]`. Tests are excluded.

#![allow(non_upper_case_globals, non_camel_case_types, non_snake_case)]
#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod pending_callback_chain;
pub mod public {
    pub mod cpp {
        pub mod fetch_retry_options;
        pub mod http_request_headers_update_params;
        pub mod optional_trust_token_params;
        pub mod session_cookie_delete_predicate;
        pub mod permissions_policy {
            pub mod client_hints_permissions_policy_mapping;
            pub mod fenced_frame_permissions_policies;
            pub mod permissions_policy_features_bitset;
        }
    }
}
pub mod trust_tokens {
    pub mod trust_token_key_filtering;
}
pub mod web_bundle {
    pub mod web_bundle_chunked_buffer;
}
pub mod websocket_throttler;
pub mod video_capture {
    pub mod public {
        pub mod cpp {
            pub mod features;
        }
    }
}
pub mod media_session {
    pub mod public {
        pub mod cpp {
            pub mod features;
        }
    }
}
pub mod cert_verifier {
    pub mod public {
        pub mod cpp {
            pub mod component_data_type;
        }
    }
}
pub mod service_manager {
    pub mod service_process_host;
}
pub mod preferences {
    pub mod tracked {
        pub mod pref_hash_store_transaction;
    }
}
pub mod shared_dictionary {
    pub mod shared_dictionary_disk_cache;
    pub mod shared_dictionary_document_request_metadata_result;
    pub mod shared_dictionary_storage_result;
    pub mod shared_dictionary_writer_on_disk;
}
pub mod tracing {
    pub mod public {
        pub mod cpp {
            pub mod perfetto {
                pub mod trace_packet_tokenizer;
            }
        }
    }
}
