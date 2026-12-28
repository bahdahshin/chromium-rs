// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of components/sync/engine, components/sync/model and
//! components/sync/service.
//!
//! Ported files:
//!
//! - `engine/loopback_server/persistent_tombstone_entity`: [`persistent_tombstone_entity`]
//! - `engine/traffic_logger`: [`traffic_logger`]
//! - `engine/syncer_proto_util`: [`syncer_proto_util`]
//! - `model/string_ordinal`: [`string_ordinal`]
//! - `service/sync_internals_util`: [`sync_internals_util`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `StringOrdinal`'s mojo `StructTraits` friend declaration: there is no mojo
//!   serialization in this crate.
//! - The logging of `DLOG` and `DVLOG` calls, and the `LogClientToServerMessage`
//!   and `LogClientToServerResponse` calls in `SyncerProtoUtil`: tracing is left
//!   out. The traffic logger is ported, and the caller decides whether to log.
//! - `GetTimeDebugString` uses the local time zone in C++. The Rust port passes
//!   `TimeDelta::ZERO`, so times are shown in UTC.
//! - `GetAPIKey` in `AddRequiredFieldsToClientToServerMessage`: the caller passes
//!   the API key.
//! - The `base::TimeDurationFormat` and `version_info` texts of
//!   `sync_internals_util`: they come from ICU and the build, so the caller
//!   supplies them through the traits [`sync_internals_util::SyncUiText`] and
//!   [`sync_internals_util::VersionInfo`].
//! - The user actionable error strings that the C++ compiles only for Android
//!   (`kNeedsUPMBackendUpgrade`) or for iOS and Android (`kDeviceManagementError`)
//!   are left out, because Linux and ChromeOS do not compile them.
//!
//! ## Tests not ported
//!
//! None. Every `TEST` and `TEST_F` of the four unit test files is ported: 2 in
//! `persistent_tombstone_entity_unittest.cc`, 8 in `syncer_proto_util_unittest.cc`,
//! 17 in `string_ordinal_unittest.cc` and 3 in `sync_internals_util_unittest.cc`.
//! The ports use the fakes that are listed under "Differences from the C++".
//!
//! ## Differences from the C++
//!
//! - Protocol bytes are `Vec<u8>` or `&[u8]`, not `std::string`.
//! - The tests of `syncer_proto_util` use a `PostBufferTransport` fake in place of
//!   `FakeConnectionManager`, which is in no slice. The fake only answers
//!   GET_UPDATES. Other message types fail with a network error.
//! - The tests of `sync_internals_util` use a `FakeSyncService` in place of
//!   `TestSyncService`, which is in no slice. The fake only holds the state that
//!   the tests read.
//! - `string_ordinal_unittest.cc` shuffles its input with `base::RandomShuffle`,
//!   which chromium-base does not have. The port shuffles with a fixed-seed
//!   generator for 200 seeds, and checks that sorting gives the same order.
//! - Binary data: the client tag hash of a tombstone is held as bytes. Its
//!   protocol field is a `String`, so `serialize_as_proto` replaces bytes that
//!   are not UTF-8 with U+FFFD. The hashes from `ClientTagHash::from_unhashed`
//!   are base64 text and are not affected.
//! - `sync_internals_util` shows the local sync backend folder with
//!   `to_string_lossy`. A path that is not UTF-8 shows U+FFFD, where the C++
//!   `AsUTF8Unsafe` keeps the bytes. The sync service URL is an ASCII
//!   canonical spec in both, so it is shown exactly.
//! - `traffic_logger` writes the message as compact JSON, because chromium-base
//!   has no pretty printer. It returns the text as `Option<String>` and does not
//!   write to the log.
//! - Unknown wire enum values in `syncer_proto_util` map to `UnknownError` and
//!   `UnknownAction`. The C++ code treats them as unreachable.
//! - Functions that take a dependency in C++ through a global or a singleton
//!   take it as a parameter, such as the feature list, the histograms, the
//!   cryptographer and the access token.
//! - `sync_internals_util` returns a `chromium_base::value::Value::Dict`. The
//!   `Stat` and `Section` classes are plain structs in a `SectionList`.
//! - `StringOrdinal` stores its bytes in a `Vec<u8>`, and a separate flag marks
//!   the invalid ordinal, where C++ uses a null string.

pub mod persistent_tombstone_entity;
pub mod string_ordinal;
pub mod sync_internals_util;
pub mod syncer_proto_util;
pub mod traffic_logger;
