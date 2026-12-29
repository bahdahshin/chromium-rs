// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the Chromium OS (ash) Boca/Babel ORCA, Chaps utility, Kcer
//! client certificate identity, challenge-response certificate, metric
//! reporting prefs, PhoneHub notification, weekly time interval, prediction
//! model component update, MediaPipe text model executor and TFLite tensor
//! conversion code.
//!
//! ## State
//!
//! This crate has not been accepted, because the C++ tests of several files
//! are not ported, and most files have not been compared with the C++.
//!
//! ## Not ported
//!
//! - The sequence checks of the C++ code are not ported. The Rust types are
//!   single-threaded and are not checked at run time.
//! - `ClientCertIdentityKcer` does not implement `net::ClientCertIdentity`, which
//!   requires `Send + Sync`. Its `AcquirePrivateKey` is an inherent method.
//! - The MediaPipe `TextClassifier` is a third-party library. It is the trait
//!   `TextClassifierTask` in `mediapipe_text_model_executor.rs`, and no
//!   implementation is provided.
//!
//! ## Tests not ported
//!
//! The following C++ tests are not ported in this pass. Each one is listed with
//! the reason it is not yet a Rust test.
//!
//! - `tachyon_client_impl_unittest.cc`: `SuccessfulRequest`, `NetworkFailure`,
//!   `HttpError`, `AuthError`. Reason: they need a fake URL loader factory
//!   (`URLLoaderFactory`), which is not yet written in this crate.
//! - `transcript_receiver_unittest.cc`: `MultipleMessages`,
//!   `VerifyEmailAndSessionId`, `RestartsStreamingWhenEndedByServer`,
//!   `NoRetryOnAuthError`, `FailAfterMaxRetries`, `ResetRetriesOnMessageReceived`,
//!   `ResetRetriesOnOkStatus`, `StartReceivingShouldResetRetries`,
//!   `OneMessageWithMultipleTranscripts`, `NewRequestResetsTranscriptBuilder`,
//!   `RequestFieldsSet`, `TranscriptReceiverMissingDataTest/FailWithMissing`.
//!   Reason: they need the fake URL loader and a fake streaming client.
//! - `chaps_util_impl_unittest.cc`: `GenerateSoftwareKeyPairSuccess`,
//!   `NotChapsProvidedSlot`, `ChapsSlotSessionFactoryFailure`, `OperationFails`,
//!   `HandlesInvalidSessionHandle_ReopenOk`,
//!   `HandlesInvalidSessionHandle_ReopenTwiceOk`,
//!   `HandlesInvalidSessionHandle_ReopenGivesUp`,
//!   `HandlesInvalidSessionHandle_ReopenFails`. Reason: they need a fake NSS
//!   slot, a fake chaps slot session and the fake factory, none of which is
//!   written yet.
//! - `client_cert_identity_kcer_unittest.cc`: `Success`,
//!   `CertDoesNotExistFailure`, `CertIsNullFailure`, `KcerIsNullFailure`.
//!   Reason: they need a fake Kcer that implements `get_key_info`.
//! - `notification_manager_impl_unittest.cc`: `SetAndClearNotificationsInternal`,
//!   `GetNotification`, `DismissNotifications`, `UpdatedNotification`,
//!   `SendInlineReply`, `ClearNotificationsOnFeatureStatusChanged`. Reason: they
//!   need a fake MultiDeviceSetup client and a fake notification access handler.
//! - `prediction_model_component_update_listener_unittest.cc`: `AddObserverAndNotify`,
//!   `AddObserverAfterReady`, `UpdateWithOlderVersion`, `GetModelWithoutObserver`,
//!   `OnModelUninstalled`, `LoadFailure`, `EmptyInstallDirIgnored`,
//!   `CorruptModelInfo`, `UseObserverTaskRunner`, `RegisterCallbackCalled`,
//!   `RerouteNonMigratedTarget`. Reason: they need a fake model provider and a
//!   fake task runner.
//! - `mediapipe_text_model_executor_unittest.cc`: `Execute`. Reason: it runs the
//!   real MediaPipe `TextClassifier` on the model file
//!   `components/test/data/optimization_guide/page_topics_128_model.tflite`,
//!   which is not in the source tree, and the classifier is a third-party library
//!   with no implementation in this crate.
//!
//! The `TranscriptBuilder` test cases are ported in `transcript_builder.rs`. The
//! placement-new case of the C++ tests is adapted to a plain constructor call.
//! The `StripWhitespaceTest` table is ported in `editor_helpers.rs`.
//!
//! ## Differences from the C++
//!
//! - `TranscriptReceiver::new` takes the task queue as its first parameter. The
//!   C++ constructor gets the task runner from the current sequence.
//! - `TranscriptReceiver`'s retry timer is cancelled in `Drop`.
//! - `NotificationManagerImpl::send_inline_reply` takes `&str` and encodes it to
//!   UTF-16, because the trait takes text, not a `std::u16string`.
//! - `ChapsUtilImpl`'s output parameters are not set to null on failure. The
//!   callers only read them on success.
//! - `TachyonClientImpl` truncates the OAuth token at its first NUL byte, as the
//!   C++ `c_str()` does.
//! - `WeeklyTimeInterval::extract_from_dict` returns `None` when the start or end
//!   value is not a dictionary.
//! - `metric_reporting_prefs` treats a non-string list item as the empty string.
//! - The `SEQUENCE_CHECKER` and `base::FeatureList` globals are replaced by values
//!   passed to the constructor, so no global state is used.
//! - The MediaPipe classifier and the TFLite tensor are not libraries here. The
//!   tensor is a `TfLiteTensor` struct with a byte buffer, a byte length, an
//!   offset into the buffer and a shape. Its data is `bytes` bytes from `offset`.
//! - `TensorData` and `MutableTensorData` return copies of the elements, not
//!   views into the storage. `MutableTensorData` writes its elements back when
//!   it is dropped. The fixed-extent overloads of the C++ are not ported: the
//!   number of elements is checked at run time.
//! - The C++ `static_assert` checks of the element types are not tests. The
//!   types that have a `TensorElement` implementation are the only accepted
//!   types, and `bool` has no vector form.
//! - `TfLiteType::UInt64` is in the type enum, because the C++ tests use
//!   `uint64_t` as an element type. The TFLite headers are not in the source
//!   tree, so the enum's values are not compared with them.
//!
//! The crate has no `unsafe` code, no `unwrap`, `expect` or `panic` on input data,
//! and no external dependencies.

pub mod cert_utils;
pub mod chaps_util_impl;
pub mod client_cert_identity_kcer;
pub mod editor_helpers;
pub mod mediapipe_text_model_executor;
pub mod metric_reporting_prefs;
pub mod notification_manager_impl;
pub mod prediction_model_component_update_listener;
pub mod tachyon_client_impl;
pub mod tflite_tensor_conversions;
pub mod transcript_builder;
pub mod transcript_receiver;
pub mod weekly_time_interval;
