// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `components/offline_pages/core`,
//! `components/themes`, `components/viz` and `components/wallet` that are
//! listed below.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `components/wallet/core/browser/data_models/wallet_pass.cc` and
//!   `boarding_pass.cc`: `WalletPass::GetPassCategory` and
//!   `BoardingPass::FromBarcode`. Their `.cc` files are not in this crate's
//!   slice. The types of the two headers are ported in [`wallet_pass`].
//!
//! ## Tests not ported
//!
//! - `components/offline_pages/core/archive_validator_unittest.cc`:
//!   `DISABLED_GetSizeAndComputeDigestOnContentUri` and
//!   `DISABLED_ValidateContentUri` are compiled only for Android, and they need
//!   a content URI from the Android MediaStore.
//!
//! ## Differences from the C++
//!
//! - The C++ classes are owned by their clients and use raw pointers and
//!   `WeakPtr`. [`snapshot_controller::SnapshotController`] and
//!   [`background_snapshot_controller::BackgroundSnapshotController`] are
//!   returned in an `Rc`, the client is held as a `Weak<dyn Client>`, and the
//!   delayed tasks hold a `Weak` to the controller. A dropped client gets no more
//!   `start_snapshot` calls.
//! - The C++ constructors read the process command line for the testing delay.
//!   Here the command line is passed in.
//! - `base::Time::LocalExplode` is not in `chromium-base`. The event logger
//!   writes dates in UTC unless the caller supplies the local time with
//!   [`offline_event_logger::OfflineEventLogger::with_local_explode`].
//! - Binary digests are `Vec<u8>`.
//! - The SHA-256 of [`archive_validator::ArchiveValidator`] runs on the
//!   [`crypto_s1::primitives::Primitives`] that the caller supplies. The
//!   constructors and the static functions take it as an argument.
//! - [`connection_notifier::ConnectionNotifier`]: a second connected
//!   notification finds the callback already taken and does nothing.
//! - `offline_page_archive_publisher` has only the declarations of the header.
//!   `PublishArchiveResult::Failure` is defined in
//!   `chrome/browser/offline_pages/android/offline_page_archive_publisher_impl.cc`
//!   and is ported as `PublishArchiveResult::failure`.
//! - `image_url_options`: the functions return the Linux and ChromeOS option
//!   values. The iOS and Android values are named constants.
//! - `renderer_settings`: the Linux build has Ozone, so `overlay_strategies` is
//!   a field. `display_id` is only for macOS, and it is not ported.
//! - `rwlock`: the methods keep the C++ names and spin as the C++ does. A
//!   counter that wraps around wraps in Rust.
//! - `vsync_parameter_listener`: the `VSyncParameterObserver` mojom interface is
//!   not in `chromium-mojom`, so it is a trait. `None` is the C++ `NullRemote`.
//! - `video_frame_pool`: `VideoFramePool` is a trait. Its capacity and
//!   utilization are default methods, and [`video_frame_pool::checked_capacity`]
//!   is the `CHECK` of the constructor.
//! - `ntp_background_data`: the `ntp::background::Collection` and `Image`
//!   messages are not in `chromium-proto`, so `create_from_proto` takes the
//!   traits [`ntp_background_data::CollectionMessage`] and
//!   [`ntp_background_data::ImageMessage`]. The filtering label is the desktop
//!   one.
//! - `wallet_http_client`: `Pass` (`pass.pb.h`) and the consent session id are
//!   not in a crate that this crate can depend on, so the trait takes them as
//!   the type parameters `P` and `S`.
//! - `page_timing_metadata_recorder`: `base::ApplyMetadataToPastSamples` is
//!   part of the sampling profiler and is in no crate, so the caller supplies
//!   it as a [`page_timing_metadata_recorder::SampleMetadataApplier`]. The C++
//!   constructor applies the initial timing with the base function, because the
//!   subclass does not exist yet. Here the constructor calls the applier that is
//!   passed in, which is the same function in production. `g_next_instance_id`
//!   is a process-wide atomic. `base::TimeTicks::Now()` is read by
//!   `monotonic_clock`, since `chromium-base` has no clock.
//! - `oauth2_upgrade_token_flow`: the base class `OAuth2ApiCallFlow` is ported
//!   into the flow, since the flow is its only subclass here. The request goes
//!   through the [`oauth2_upgrade_token_flow::ApiCallLoaderFactory`] that the
//!   caller supplies, in place of `network::SimpleURLLoader`. The loader's retry
//!   options and the credentials mode belong to that implementation. The C++
//!   `GaiaUrls::GetInstance()` is not available, so the endpoint URL is passed
//!   to the constructor. The histograms go to the [`chromium_base::metrics::Histograms`]
//!   that is passed to the constructor. The traffic annotation object is built
//!   by the network, so the flow keeps only its id.
//! - `walletable_pass_ingestion_utils`: `base::Time::FromUTCString` is NSPR's
//!   `PR_ParseTimeString`, which `chromium-base` does not have. The caller
//!   supplies it as a [`walletable_pass_ingestion_utils::UtcTimeParser`].
//!   `ParseTime` reads the C string up to its first NUL byte, as the C++ does.
//!   The barcode value is `Vec<u8>`, since the C++ `std::string` may hold any
//!   bytes. `wallet_barcode` and `wallet_pass` hold the types of the data
//!   model headers, which no crate has.
//!
//! ## C++ files covered
//!
//! - `components/offline_pages/core/archive_validator.h` and `.cc` as
//!   [`archive_validator`]
//! - `components/offline_pages/core/background/connection_notifier.h` and `.cc`
//!   as [`connection_notifier`]
//! - `components/offline_pages/core/background_snapshot_controller.h` and `.cc`
//!   as [`background_snapshot_controller`]
//! - `components/offline_pages/core/model/offline_page_upgrade_types.h` and
//!   `.cc` as [`offline_page_upgrade_types`]
//! - `components/offline_pages/core/offline_event_logger.h` and `.cc` as
//!   [`offline_event_logger`]
//! - `components/offline_pages/core/offline_page_archive_publisher.h` as
//!   [`offline_page_archive_publisher`]
//! - `components/offline_pages/core/snapshot_controller.h` and `.cc` as
//!   [`snapshot_controller`]
//! - `components/themes/common/image_url_options.h` and `.cc` as
//!   [`image_url_options`]
//! - `components/themes/ntp_background_data.h` and `.cc` as
//!   [`ntp_background_data`]
//! - `components/viz/common/display/renderer_settings.h` and `.cc` as
//!   [`renderer_settings`]
//! - `components/viz/service/debugger/rwlock.h` and `.cc` as [`rwlock`]
//! - `components/viz/service/display_embedder/vsync_parameter_listener.h` and
//!   `.cc` as [`vsync_parameter_listener`]
//! - `components/viz/service/frame_sinks/video_capture/video_frame_pool.h` and
//!   `.cc` as [`video_frame_pool`]
//! - `components/wallet/core/browser/network/wallet_http_client.h` as
//!   [`wallet_http_client`]
//! - `components/page_load_metrics/renderer/page_timing_metadata_recorder.h`
//!   and `.cc` as [`page_timing_metadata_recorder`]
//! - `components/signin/internal/identity_manager/oauth2_upgrade_token_flow.h`
//!   and `.cc` as [`oauth2_upgrade_token_flow`], with the base class of
//!   `google_apis/gaia/oauth2_api_call_flow.cc`
//! - `components/wallet/core/browser/ingestion/walletable_pass_ingestion_utils.h`
//!   and `.cc` as [`walletable_pass_ingestion_utils`], with the data model
//!   headers `data_models/wallet_barcode.h`, `wallet_pass.h` and
//!   `boarding_pass.h` as [`wallet_barcode`] and [`wallet_pass`]

pub mod archive_validator;
pub mod background_snapshot_controller;
pub mod connection_notifier;
pub mod image_url_options;
mod monotonic_clock;
pub mod ntp_background_data;
pub mod oauth2_upgrade_token_flow;
pub mod offline_event_logger;
pub mod offline_page_archive_publisher;
pub mod offline_page_upgrade_types;
pub mod page_timing_metadata_recorder;
pub mod renderer_settings;
pub mod rwlock;
pub mod snapshot_controller;
pub mod video_frame_pool;
pub mod vsync_parameter_listener;
pub mod wallet_barcode;
pub mod wallet_http_client;
pub mod wallet_pass;
pub mod walletable_pass_ingestion_utils;
