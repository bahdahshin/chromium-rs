// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of `chrome/browser` (media, metrics, nearby sharing,
//! notifications, predictors, preloading, profile keep-alive, and bound
//! session refresh).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `chrome/browser/media/remoting_bridge.{h,cc}`: [`remoting_bridge`].
//! - `chrome/browser/metrics/critical_user_journeys/features.{h,cc}`:
//!   [`critical_user_journeys_features`].
//! - `chrome/browser/nearby_sharing/contacts/nearby_share_contact_manager.{h,cc}`:
//!   [`nearby_share_contact_manager`].
//! - `chrome/browser/nearby_sharing/logging/proto_to_dictionary_conversion.{h,cc}`:
//!   [`proto_to_dictionary_conversion`].
//! - `chrome/browser/nearby_sharing/nearby_share_error.h`: [`nearby_share_error`].
//! - `chrome/browser/nearby_sharing/transfer_metadata.{h,cc}`: [`transfer_metadata`].
//! - `chrome/browser/notifications/notification_handler.{h,cc}`:
//!   [`notification_handler`].
//! - `chrome/browser/notifications/scheduler/public/notification_scheduler_types.{h,cc}`:
//!   [`notification_scheduler_types`].
//! - `chrome/browser/predictors/predictors_features.{h,cc}`:
//!   [`predictors_features`].
//! - `chrome/browser/preloading/preloading_features.{h,cc}`:
//!   [`preloading_features`].
//! - `chrome/browser/profiles/keep_alive/profile_keep_alive_types.{h,cc}`:
//!   [`profile_keep_alive_types`].
//! - `chrome/browser/signin/bound_session_credentials/bound_session_refresh_cookie_fetcher.{h,cc}`:
//!   [`bound_session_refresh_cookie_fetcher`].
//!
//! The Nearby Share messages that the C++ reads come from protos that no crate
//! of chromium-proto has. They are plain structs in [`nearby_share_protos`].
//!
//! ## Not ported
//!
//! - Code that is compiled only for Android is left out: the journey features
//!   of `features.{h,cc}` are declared only when the platform is not Android.
//!   The defaults of `kCriticalUserJourneyService`, `kLoadingPredictorPrefetch`
//!   and `kDSEPrearmDefaultMemoryThresholdMb` are the values for systems other
//!   than Android. These cover Linux and ChromeOS.
//! - The `operator<<` of `ProfileKeepAliveOrigin` and of the bound session
//!   result is `Display`.
//! - The `ProtoToDictionary` conversions take the plain structs of
//!   [`nearby_share_protos`], not the generated protos.
//! - `nearby_share::mojom::TransferStatus` and `TransferMetadata` are declared
//!   in `chrome/browser/ui/webui/nearby_share/nearby_share.mojom`, which
//!   chromium-mojom does not have. [`transfer_metadata`] holds their Rust forms.
//! - The `RemotingBridge` Mojo `Remote` and `Receiver` are the ones of
//!   `chromium_mojom::bindings`, which work in one thread. The C++ thread
//!   checker is not ported.
//!
//! ## Tests not ported
//!
//! The C++ files of this slice have no unit tests.
//!
//! ## Differences from the C++
//!
//! - Feature lists are passed to the functions that read them. The C++ reads
//!   the global `FeatureList`. The journey parameters of `TimeDelta` type are
//!   read with [`critical_user_journeys_features::TimeDeltaParam`], since
//!   `chromium_base` does not implement its parameter trait for `TimeDelta`.
//! - `RemotingBridge` clients are `Weak` pointers. A client that is dropped
//!   without reporting `OnClientDestroyed()` is skipped when it is called.
//! - `UserActionData` equality compares client type, action type and guid,
//!   as the C++ `operator==` does.
//! - The bridge owns its receiver, as `MakeSelfOwnedReceiver` does, and is
//!   released when the remote end of the pipe closes.
//! - The mojom `TransferMetadata::token` is text, since the mojom `string` is
//!   UTF-8 text. The UKey2 token is text in the C++ too.
//! - `ButtonClickInfo::type` is `type_`, since `type` is a keyword.

pub mod bound_session_refresh_cookie_fetcher;
pub mod critical_user_journeys_features;
pub mod nearby_share_contact_manager;
pub mod nearby_share_error;
pub mod nearby_share_protos;
pub mod notification_handler;
pub mod notification_scheduler_types;
pub mod predictors_features;
pub mod preloading_features;
pub mod profile_keep_alive_types;
pub mod proto_to_dictionary_conversion;
pub mod remoting_bridge;
pub mod transfer_metadata;
