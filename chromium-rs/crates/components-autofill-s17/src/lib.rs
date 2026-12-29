// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `components/autofill/core/browser`
//! (crowdsourcing, metrics, ml_model and payments) and
//! `components/paint_preview/common/file_utils`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `components/autofill/core/browser/crowdsourcing/server_prediction_overrides`
//! - `components/autofill/core/browser/metrics/payments/amount_extraction_metrics`
//! - `components/autofill/core/browser/metrics/payments/filled_card_information_bubble_metrics`
//! - `components/autofill/core/browser/ml_model/field_classification_model_encoder_dictionary`
//! - `components/autofill/core/browser/payments/amount_extraction_heuristic_regexes`
//! - `components/autofill/core/browser/payments/payments_access_token_fetcher`
//! - `components/autofill/core/browser/payments/multiple_request_payments_network_interface_base`
//! - `components/autofill/core/browser/payments/payments_network_interface_base`
//! - `components/autofill/core/browser/payments/payments_requests/get_details_for_create_card_request`
//! - `components/paint_preview/common/file_utils`
//!
//! The module `payments_network_common` holds what the two network interfaces
//! share. It has no C++ file of its own.
//!
//! ## Not ported
//!
//! - Nothing in the files above is left out. The C++ log messages (`LOG`,
//!   `DVLOG`) are not written, since no logging is in this crate.
//! - `variations::CreateSimpleURLLoaderWithVariationsHeader` is not exported by
//!   any crate. It is the trait `VariationsSimpleUrlLoaderFactory`, which the
//!   caller supplies.
//! - `signin::IdentityManager` is taken as the trait `PaymentsIdentityManager`,
//!   which has the calls that the payments code makes. `AccountInfoGetter` is
//!   the trait of `components-search-engines-s1`.
//!
//! ## Tests not ported
//!
//! - `multiple_request_payments_network_interface_base_unittest.cc`: all 7 tests
//!   are ported (`success`, `access_token_fetch_failed`,
//!   `access_token_expired_retry_succeeded`, `access_token_expired_retry_failed`,
//!   `response_error`, `request_canceled` and
//!   `delegate_destroys_network_interface_in_response`). They use a fake identity
//!   manager and a fake URL loader factory that keeps the mojo pipes open. The
//!   C++ fixture `PaymentsNetworkInterfaceTestBase` is replaced by the `Harness`.
//!   `payments_network_interface_base` has no unit test file in the C++ tree.
//!
//! The tests of the other ported files are ported: server prediction overrides (9),
//! the token encoder dictionary (3), the amount extraction regexes (4), the payments
//! access token fetcher (6) and the get-details request (5). The access token
//! fetcher tests use a fake identity manager instead of `IdentityTestEnvironment`.
//!
//! ## Differences from the C++
//!
//! - Histograms are recorded into the `Histograms` in `PaymentsNetworkDeps`. The
//!   C++ uses global state.
//! - The identity manager does not return a handle for a token fetch, as the C++
//!   `AccessTokenFetcher` does. The fetch is started with `start_access_token_fetch`,
//!   and its result is given back with `access_token_fetch_finished` and the id
//!   of the fetch. The id carries the owner of the fetch in its high 32 bits (see
//!   `payments_network_common`), so a result reaches the fetcher that asked for it.
//!   Cancelling a fetch drops its id, and a result for an id that is no longer
//!   current is ignored.
//! - `PaymentsAccessTokenFetcher` reports `Result<String, GoogleServiceAuthError>`
//!   where C++ uses `std::variant`.
//! - The request is taken out of the interface before `RespondToDelegate` runs, so
//!   that the delegate can start a request from its callback. This is the
//!   behaviour of `kAllowReentryFromRespondToDelegate`; the flag itself is not read.
//! - `GetRequestUrl` does not write the `--sync-url` log message.
//! - `MultipleRequestPaymentsNetworkInterfaceBase::operations_for_testing` returns
//!   the ids of the operations, and `operation_for_testing` returns one operation.
//!   The C++ returns the map.
//! - A `RequestId` is a newtype over the UUID text.
//! - A request that is cancelled while its token is fetched sends nothing. Its
//!   operation is removed without a result when the token arrives.
//! - Without an account info getter, the interface's own token fetch (the path
//!   without the payments fetcher) asks for a token of an empty account id. The
//!   C++ requires the getter on that path, and this port does not stop there.
//! - If the URL loader of a response is gone when its callback runs, the response
//!   code is -1, which is the code of a response without headers.
//! - The UKM event and metric names (`Autofill.AmountExtractionComplete`,
//!   `SuccessLatencyInMillis`, ...) are taken from the generated builder names,
//!   because `ukm.xml` is not in the source tree. They were not compared with it.
//! - The amount extraction regex singleton is a thread-local, reached through
//!   `amount_extraction_heuristic_regexes::with_instance`.
//! - The access token fetcher takes its identity manager and its
//!   `FeatureList` as arguments, and receives the token result through
//!   `access_token_fetch_finished`. See its module documentation.

pub mod amount_extraction_heuristic_regexes;
pub mod amount_extraction_metrics;
pub mod field_classification_model_encoder_dictionary;
pub mod filled_card_information_bubble_metrics;
pub mod get_details_for_create_card_request;
pub mod multiple_request_payments_network_interface_base;
pub mod paint_preview_file_utils;
pub mod payments_access_token_fetcher;
pub mod payments_network_common;
pub mod payments_network_interface_base;
pub mod server_prediction_overrides;
