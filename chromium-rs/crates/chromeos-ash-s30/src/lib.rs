// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the C++ files of the `chromeos/ash/components` slice s30: the
//! Boca session API requests, the carrier lock topic subscription request,
//! the editor consent status, the cryptohome key helpers, the provider
//! singletons (favicon, history, manta, template URL), the Mantis untrusted
//! service, the cryptohome based auth factor engine, the policy weekly time,
//! the smbfs file path traits and the system web app types.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The C++ `LOG` and `DLOG` lines. They are diagnostics only.
//! - `CryptohomeCore::Get()` and the other globals of `AuthParts`. The crate has
//!   no global, so the engine takes its core as a parameter.
//! - The provider `Get()` functions that read the process-wide `Get()` of the
//!   service. The service types are in no crate of this port. Each provider
//!   takes its service as an associated type, and the singleton is kept by
//!   [`provider_registry`].
//! - The `DCHECK_CALLED_ON_VALID_SEQUENCE` checks of `MantisUntrustedService`.
//!   The port does not check the sequence.
//!
//! ## Tests not ported
//!
//! Every `TEST`, `TEST_F` and `TEST_P` of the eight unit test files is ported
//! as a `#[test]` in the module of the code it tests. Each parameterised test
//! is a table of its cases in one `#[test]`. The cases are the same, but the
//! parameter names of the C++ test output are not reproduced.
//!
//! The C++ boca and topic tests send each request through a `RequestSender`
//! or a `SimpleURLLoader` to an embedded HTTP server. This crate has no fake
//! network: `test_support::FakeSender` has no URL loader factory, so no
//! request is sent. The gaps, per test:
//!
//! - The success tests `AddMultipleStudentAndSucceed`,
//!   `AddEmptyStudentListAndSucceed`, `RemoveMultipleStudentAndSucceed`,
//!   `RemoveEmptyStudentListAndSucceed`, `RenotifyMultipleStudentAndSucceed`,
//!   `RenotifyEmptyStudentListAndSucceed`, `StudentHeartbeatSucceed`,
//!   `UpdateActivityAndSucceed` and `UpdateEmptyActivityAndSucceed` give the
//!   reply to `on_data_parsed` directly. The body is not parsed on the
//!   blocking task queue. The method, the path, the `Content-Type` and the
//!   body are checked on the hooks (`get_request_type`, `get_url`,
//!   `get_content_data`), not on the wire.
//! - The failure tests `AddStudentsAndFail`, `RemoveStudentAndFail`,
//!   `RenotifyStudentAndFail`, `StudentHeartbeatFail` and
//!   `UpdateActivityAndFail` call `run_callback_on_premature_failure` with
//!   `HTTP_INTERNAL_SERVER_ERROR` directly. They do not send an HTTP 500
//!   response through `process_url_fetch_results`: the response code is kept
//!   in the state of `UrlFetchRequestBase`, which is private to
//!   `google-apis-common-s1`, and this crate cannot set it. So the failure
//!   branch of `process_url_fetch_results` is not run by these tests.
//! - The topic tests `RequestSuccessful`, `ResponseNetError`,
//!   `ResponseHttpNotOK`, `ResponseAuthenticationFailed`,
//!   `ResponseInternalFailure`, `ResponseTooManySubscribers`,
//!   `ResponseInvalidSender`, `ResponseInvalidParameters` and
//!   `ResponseQuotaExceeded` give a `LoadResult` to `on_url_load_complete`
//!   directly. The C++ tests give the response to the test URL loader factory,
//!   so the response handling of the loader is not run. `RequestSubscriptionData`
//!   and `RequestUnsubscriptionData` check the method, the URL, the
//!   authorization header and the form pairs of `build_request`, as the C++
//!   tests check the upload of the loader.
//!
//! ## Synchronous reply to `start_auth_session`
//!
//! `CryptohomeBasedEngine::start_auth_flow` holds the core mutably while
//! `start_auth_session` runs. If the core calls
//! `on_cryptohome_auth_session_started` before that call returns, the engine
//! does not look up the factor at once: it records the reply and looks the
//! factor up when `start_auth_session` has returned. The observer is still
//! told within `start_auth_flow`. The test
//! `synchronous_session_start_is_looked_up_after_the_call` uses a core that
//! replies synchronously. The C++ code looks the factor up inside the reply.
//! Here the look-up and the observer call happen after the core's
//! `start_auth_session` call has returned.
//!
//! ## Differences from the C++
//!
//! - The provider singletons are per thread (`thread_local!`), not per process.
//!   Each singleton is keyed by its abstract class, as the C++ `g_instance` is:
//!   one provider of `FaviconServiceProvider`, `HistoryServiceProvider`,
//!   `MantaServiceProvider` or `TemplateURLServiceProvider` is registered at a
//!   time, whatever subclass registers. The key is a private marker type of each
//!   provider module.
//! - `WeeklyTime::GetLocalWeeklyTime` takes its local time zone as a parameter
//!   (`LocalTimeZone`). The C++ function reads the system zone. The tests of
//!   `CorrectFromExploded` use fixed times, not `Time::Now()`.
//! - `CreateKeyDefFromUserContext` and `CreateAuthorizationKeyDefFromUserContext`
//!   take a `Primitives` parameter, because the challenge response label is
//!   generated by a `Primitives` trait object.
//! - `FilePathMojomTraits::Read` returns `None` for a path that does not
//!   round-trip, and the C++ traits return a `bool`.
//! - `TopicSubscriptionRequest::GetStatusFromError` takes the text after
//!   `Error=` with `get(7..)`, so a body that ends exactly after `Error=` gives
//!   an empty message and does not panic.
//! - The `Boca` request bodies are built as JSON `Dict` values. The keys are
//!   sorted (the `BTreeMap` order), not in insertion order.
//! - The `student_ids()` and `active_tab_title()` getters of the boca requests
//!   return a copy (`Vec<String>`, `String`), not a reference to the field.
//!   `session_id()` and `device_id()` of the heartbeat and update requests
//!   also return a copy.

pub mod add_students_request;
pub mod cryptohome_based_engine;
pub mod cryptohome_parameter_utils;
pub mod editor_consent_status;
pub mod favicon_service_provider;
pub mod file_path_mojom_traits;
pub mod history_service_provider;
pub mod manta_service_provider;
pub mod mantis_untrusted_service;
pub mod provider_registry;
pub mod remove_student_request;
pub mod renotify_student_request;
pub mod student_heartbeat_request;
pub mod system_web_app_type;
pub mod template_url_service_provider;
pub mod topic_subscription_request;
pub mod update_student_activities_request;
pub mod url_template;
pub mod weekly_time;

#[cfg(test)]
mod test_support;
