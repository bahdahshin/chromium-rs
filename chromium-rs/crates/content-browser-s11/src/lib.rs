// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `content/browser`, `content/common`,
//! `content/public/browser`, `content/services/resource_broker` and
//! `google_apis`. Part of the slice `content-browser-s11`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `content/browser/sandboxed_opaque_origin_creator.h` and `.cc`
//! - `content/public/browser/presentation_request.h` and `.cc`
//! - `content/common/input/synthetic_smooth_drag_gesture_params.h` and `.cc`
//! - `content/common/input/synthetic_tap_gesture_params.h` and `.cc`
//! - `content/services/resource_broker/observation_record.h`
//! - `content/services/resource_broker/observation_table.h` and `.cc`
//! - `content/services/resource_broker/eligibility_evaluator.h` and `.cc`
//! - `content/public/browser/unowned_inner_web_contents_client.h` and `.cc`
//! - `content/public/browser/direct_sockets_delegate.h` (a trait)
//! - `content/browser/sms/sms_parser.h` and `.cc`
//! - `content/browser/webid/delegation/evt_verifier.h` and `.cc`
//! - `content/app/locale_posix.h` and `.cc`
//! - `content/common/memory_coordinator/forwarding_memory_consumer_registry.h` and `.cc`
//! - `content/services/resource_broker/resource_broker_service_impl.h` and `.cc`
//!   (the trait `ResourceBrokerService` is the mojom interface
//!   `resource_broker.ResourceBrokerService`, which has the one method
//!   `Initialize`; `ResourceBrokerServiceImpl::with_receiver` binds a
//!   `PendingReceiver` of `chromium_mojom::bindings` to a `ReceiverTarget`,
//!   which holds a `Weak` pointer to the service, so that the service and the
//!   pipe do not own each other)
//! - `content/browser/xr/metrics/session_tracker.h`
//! - `google_apis/drive/request_util.h` and `.cc`
//! - `google_apis/gaia/register_bound_session_payload.h` and `.cc`
//! - `google_apis/people/people_api_request_types.h` and `.cc`
//! - `google_apis/tasks/tasks_api_request_types.h` and `.cc`
//!
//! ## Partly ported
//!
//! - `content/public/browser/picture_in_picture_window_controller.h`: the
//!   trait [`picture_in_picture_window_controller::PictureInPictureWindowController`]
//!   is ported, and so are the two static functions
//!   `GetOrCreateVideoPictureInPictureController()` and
//!   `GetOrCreateDocumentPictureInPictureController()`, as the trait
//!   [`picture_in_picture_window_controller::PictureInPictureControllerFactory`].
//!   The C++ classes that return the controllers are in no crate, so the
//!   caller supplies the two lookups.
//!
//! ## Tests not ported
//!
//! - `content/services/resource_broker/body_pump_unittest.cc` and
//!   `proxy_url_loader_factory_unittest.cc` are in files that are not listed
//!   above and are not ported.
//! - `content/common/memory_coordinator/forwarding_memory_consumer_registry_unittest.cc`:
//!   the `SetUp` of the fixture checks `base::MemoryConsumerRegistry::Get()`
//!   and `Exists()`, the process-wide singleton. This port has no such
//!   singleton, so those two checks are not ported.
//!
//! Ported tests: `GenerateIfMatchHeaderTest` (`google_apis/drive`),
//! `SandboxedOpaqueOriginCreatorTest` (four tests), `ObservationTableTest`
//! (two tests), `RegisterBoundSessionPayloadTest` (25 tests),
//! `PeopleApiRequestTypesTest` (17 tests), `TasksApiRequestTypesTest` (one
//! test), `EligibilityEvaluatorTest` (nine tests),
//! `SessionTrackerTest` (one test), `EvtVerifierTest` (18 tests),
//! `SmsParserTest` (36 tests), `LocalePosixTest` (seven tests, run against a
//! fake C library), `ForwardingMemoryConsumerRegistryTest` (six tests, and one
//! test of the `is_disabled` hook), and
//! `ResourceBrokerServiceImplTest` (four tests, plus one test that calls
//! `initialize` directly). `ObservationTableTest.ZeroMaxEntriesCheckFails`
//! and the death tests are `#[should_panic]` tests, since `EXPECT_CHECK_DEATH`
//! is a death test.
//!
//! The sms parser, the evt verifier, the locale code and the forwarding
//! registry are ported too, with these differences:
//!
//! - `sms_parser` matches the one fixed RE2 pattern with a hand-written
//!   matcher, so no regex crate is needed. `SmsParser::parse` takes a `&str`,
//!   since the Mojo string is UTF-8.
//! - `evt_verifier` takes the key library through the traits `SignLibrary`
//!   (from `content-browser-s8`) and `EvtLibrary`, which adds `sha256`. The
//!   tests use a fake that signs with a SHA-256 over the key kind, the public
//!   key and the data.
//! - `forwarding_memory_consumer_registry` forwards to the main registry through
//!   a `MainMemoryConsumerRegistry` trait and posts with a `RemotePoster`.
//!   Forwarded consumers are kept in a thread-local table keyed by an id. The
//!   C++ reads the feature overrides of the memory consumers in its
//!   constructor; here the caller gives them as `is_disabled`, and a consumer
//!   that it disables is neither forwarded nor notified. The C++ registration
//!   does nothing when there is no main-thread task runner. Here the caller
//!   gives the posters, so that case does not arise.
//! - `locale_posix` calls `setlocale` through `CLibraryLocale`, so the process
//!   locale is not changed by the tests.
//!
//! ## Differences from the C++
//!
//! - `SandboxedOpaqueOriginCreator` takes no `base::PassKey`. Both functions
//!   are plain functions, and nothing restricts their callers.
//! - `ObservationRecord::partition_key` is an `Option`. `None` is the empty
//!   `UnguessableToken` of the C++ default constructor.
//! - `ObservationTable` is a `VecDeque` in place of `base::circular_deque`.
//!   `ObservationTable::new` panics where the C++ `CHECK_GT` fails.
//! - The synthetic gesture parameters are structs that hold the base
//!   `SyntheticGestureParamsBase` in a field, and implement the trait
//!   `SyntheticGestureParams`, in place of C++ inheritance.
//! - `RegisterBoundSessionPayload` and its nested types are plain structs at
//!   module level. The field `type` is `r#type`. The parser is
//!   `RegisterBoundSessionPayload::parse_from_json`, and it takes a
//!   `chromium_base::value::Dict`. The test helper allows trailing commas, as
//!   `base::test::ParseJsonDict` does.
//! - `TaskRequestPayload::status` is `media_capabilities_s1`'s `TaskStatus`,
//!   whose `Unknown` is the C++ default.
//! - `eligibility_evaluator`: the checks take an `EligibilityDeps` argument,
//!   which gives the current time (`base::Time::Now()`) and the header parser's
//!   dependencies. The `Net.HttpResponseCode2` histogram of the header parser
//!   goes through the same trait, and it is not recorded by the tests. The
//!   `URLResponseHead` keeps the serialized header block, so each check parses
//!   it again. `EligibilityFailureReason` is a struct with `u32` constants.
//!   The test fake parses RFC 1123 dates only.
//! - `SessionTracker::new` takes a `chromium_base::time::Clock` for the start
//!   and stop times. `record_entry` takes the recorder as a parameter, and it
//!   panics where the C++ `CHECK` on `UkmRecorder::Get()` fails. The one extra
//!   test `session_end_before_start_is_invalid` checks the `-1` result.
//! - `UnownedInnerWebContentsClient::PassKey` is a unit struct with a private
//!   field. Rust has no `friend`, so `get_pass_key` is private, and the
//!   `GuestContentsHandle` of another crate cannot call it.
//! - `DirectSocketsDelegate` takes its `BrowserContext` and `RenderFrameHost`
//!   as associated types.
//! - `ResourceBrokerServiceImpl::initialize` takes `Option<BrokerConfig>`,
//!   where the C++ message carries a nullable pointer. The nonce is
//!   `Option<UnguessableToken>`, since an `UnguessableToken` is never zero.
//!   `ResourceBrokerServiceImpl::config_for_testing` returns an `Option`.
//! - The constructor takes a `PendingReceiver` and returns an
//!   `Rc<RefCell<ResourceBrokerServiceImpl>>`, since the receiver needs a shared
//!   target. The C++ service is owned by its caller.

pub mod direct_sockets_delegate;
pub mod eligibility_evaluator;
pub mod evt_verifier;
pub mod forwarding_memory_consumer_registry;
pub mod locale_posix;
pub mod observation_record;
pub mod observation_table;
pub mod people_api_request_types;
pub mod picture_in_picture_window_controller;
pub mod presentation_request;
pub mod register_bound_session_payload;
pub mod request_util;
pub mod resource_broker_service_impl;
pub mod sandboxed_opaque_origin_creator;
pub mod session_tracker;
pub mod sms_parser;
pub mod synthetic_smooth_drag_gesture_params;
pub mod synthetic_tap_gesture_params;
pub mod tasks_api_request_types;
pub mod unowned_inner_web_contents_client;
