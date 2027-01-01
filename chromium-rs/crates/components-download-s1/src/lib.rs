// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of parts of Chromium's download service, and of other small
//! components that share its slice.
//!
//! C++ files covered:
//!
//! - `components/download/public/background_service/features.h` and `.cc` as
//!   [`features`]
//! - `components/download/internal/background_service/config.h` and `.cc` as
//!   [`config`]
//! - `components/download/public/background_service/client.h` and `.cc` as
//!   [`client`]
//! - `components/download/public/background_service/clients.h` and `.cc` as
//!   [`clients`]
//! - `components/download/public/background_service/download_params.h` and
//!   `.cc` as [`download_params`]
//! - `components/download/internal/background_service/entry.h` and `.cc` as
//!   [`entry`]
//! - `components/download/internal/background_service/proto_conversions.h` and
//!   `.cc` as [`proto_conversions`]
//! - `components/download/public/common/download_path_reservation_tracker.h`
//!   as [`download_path_reservation_tracker`]
//! - `components/data_sharing/public/logger.h` and `.cc` as
//!   [`data_sharing_logger`]
//! - `components/sqlite_vfs/pending_file_set.h` and `.cc` as [`pending_file_set`]
//! - `components/unexportable_keys/background_task_type.h` and `.cc` as
//!   [`background_task_type`]
//! - `components/browser_actuator/public/browser_actuator_task_client.h` and
//!   `.cc` as [`browser_actuator_task_client`]
//! - `components/private_ai/common/private_ai_logger.h` and `.cc` as
//!   [`private_ai_logger`]
//! - `components/account_manager_core/account.h` and `.cc` as [`account`]
//! - `components/media_message_center/media_notification_item.h` and `.cc` as
//!   [`media_notification_item`]
//! - `components/media_router/common/media_route_provider_helper.h` and `.cc`
//!   as [`media_route_provider_helper`]
//! - `components/permissions/permission_request_enums.h` as
//!   [`permission_request_enums`]
//! - `components/webrtc/media_capture_indicator.h` and `.cc` as
//!   [`media_capture_indicator`]
//! - `components/page_image_service/metrics_util.h` and `.cc` as
//!   [`metrics_util`]
//!
//! The proto messages of `components/download/internal/background_service/proto`
//! are written out in [`proto`], because no crate generates them.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `media_capture_indicator.cc`: the check in `MediaCaptureIndicator::
//!   Observer::~Observer` that the observer was removed from the list before it
//!   is destroyed. The list keeps `Weak` references, and an observer does not
//!   know its list, so the check cannot be made. A dropped observer is never
//!   called again. The destructor of `MediaCaptureIndicator` has the same kind
//!   of gap: the check that its observer list is empty (`check_empty`) is not
//!   made, because the trait does not own the list.
//! - The logging in `private_ai_logger.cc` (`VLOG` and `LOG(ERROR)`).
//! - The implementations of the static methods of
//!   `DownloadPathReservationTracker`, the `DownloadItem` class and the
//!   constructors and destructors of the interfaces that have no state. The
//!   trait [`download_path_reservation_tracker::DownloadPathReservationTracker`]
//!   is the interface that the implementation supplies.
//! - The implementations of `BrowserActuatorTaskClient`. Only the interface is
//!   here.
//! - `download::CompletionInfo` and `download::DownloadMetaData` (in
//!   `download_metadata.h`, which no crate ports). [`client::Client`] takes them
//!   as associated types.
//! - `MediaNotificationView`, `content::WebContents`, `base::Location` and
//!   `base::File`. [`media_notification_item::MediaNotificationItem`] and
//!   [`media_capture_indicator::MediaCaptureIndicator`] take the view and the web
//!   contents as type parameters. [`private_ai_logger::Location`] and
//!   [`pending_file_set::File`] are small types of this crate.
//! - `COUNT` and `NUM` entries of the enums, which only count their values.
//! - The wire encoding of the proto messages: [`proto`] holds them as structs.
//!
//! ## Tests not ported
//!
//! None. Every `TEST_F` of `proto_conversions_unittest.cc`, the `TEST` of
//! `private_ai_logger_unittest.cc` and the three `TEST_F` of
//! `pending_file_set_unittest.cc` are ported with their inputs and expected
//! values. The C++ helpers `test::BuildEntry` and `test::CompareEntry` are
//! written in the test module of [`proto_conversions`]. The
//! `TRAFFIC_ANNOTATION_FOR_TESTS` tag is replaced by a tag with a fixed number,
//! which the tests only carry through the conversions.
//!
//! ## Differences from the C++
//!
//! - Functions that read the global feature list or the current time take them
//!   as arguments: `create_from_finch` and the `proto_conversions` functions
//!   take a `FeatureList`, and `Entry::from_params` takes the creation time.
//! - `Client` has associated types for `CompletionInfo` and `DownloadMetaData`,
//!   and its map type [`clients::DownloadClientMap`] is generic over the client.
//! - `GetUploadDataCallback` and the other callbacks are boxed `FnOnce` values.
//!   The observer lists of [`private_ai_logger`] and [`media_capture_indicator`]
//!   hold `Weak` references, as `base::ObserverList` does with raw pointers.
//! - `Configuration::default()` leaves `network_startup_delay_backgroud_task`
//!   at zero, as the C++ constructor does. `create_from_finch` sets it.
//! - A `credentials_mode` number that the `network::mojom::CredentialsMode` enum
//!   does not list is read as `kInclude`. The C++ keeps the number in the enum.
//! - `Entry::estimate_memory_usage` adds the lengths of the strings and the
//!   custom data. It does not count allocator or container overhead, which
//!   `base::trace_event::EstimateMemoryUsage` adds.
//! - Client data is kept as bytes: header names and values, custom data, the
//!   target path and the response headers. The URLs, the method and the guid are
//!   strings. A canonical URL is ASCII, so the conversion of the spec does not
//!   replace any byte.
//! - `PathValidationResult` and the other C++ enums use the same numbers. Their
//!   names are in Rust style.
//! - `AccountType`'s `operator<<` has no `CHECK`: the enum has one value, so the
//!   check always passes.
//! - `UmaHistogramEnumerationForClient` records into a [`chromium_base::metrics::Histograms`]
//!   that the caller passes in.
//! - The check that the sample is a valid enum value in
//!   `UmaHistogramEnumerationForClient` is the type system: only the three enums of
//!   [`metrics_util`] can be recorded.

pub mod account;
pub mod background_task_type;
pub mod browser_actuator_task_client;
pub mod client;
pub mod clients;
pub mod config;
pub mod data_sharing_logger;
pub mod download_params;
pub mod download_path_reservation_tracker;
pub mod entry;
pub mod features;
pub mod media_capture_indicator;
pub mod media_notification_item;
pub mod media_route_provider_helper;
pub mod metrics_util;
pub mod pending_file_set;
pub mod permission_request_enums;
pub mod private_ai_logger;
pub mod proto;
pub mod proto_conversions;
