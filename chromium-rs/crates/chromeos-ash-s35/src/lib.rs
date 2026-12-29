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
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//! Every C++ test of the crate is ported, except the one below.
//!
//! - `mediapipe_text_model_executor_unittest.cc`: `Execute`. Reason: it runs the
//!   real MediaPipe `TextClassifier` on the model file
//!   `components/test/data/optimization_guide/page_topics_128_model.tflite`.
//!   That file is not in the source tree (only `.proto` files match its name),
//!   and the classifier is a third-party library with no implementation in this
//!   crate. Its expected topic `303` is a result of that model, so a fake
//!   classifier would only read the value back.
//!
//! The ported tests use fakes, written in each file's `tests` module:
//!
//! - `prediction_model_component_update_listener.rs`: all 20 tests of the C++ file,
//!   with the same names in snake_case.
//! - `transcript_receiver.rs`: all 11 `TEST_F` tests and the three
//!   `TranscriptReceiverMissingDataTest` cases, as 14 Rust tests.
//! - `chaps_util_impl.rs`: all 8 tests. The fake NSS slot takes the SHA-1 of the
//!   modulus as the CKA_ID. The `CKR_FUNCTION_FAILED` (0x6) and
//!   `CKR_OBJECT_HANDLE_INVALID` (0x82) values are taken from PKCS #11 v2.20,
//!   because `pkcs11t.h` is not in the source tree.
//! - `tachyon_client_impl.rs`: `SuccessfulRequest`, `NetworkFailure`, `HttpError`
//!   and `AuthError`. The fake URL loader factory answers through the mojom data
//!   pipes, as the scripted server of `services-network-s7` does.
//! - `client_cert_identity_kcer.rs`: `Success`, `CertDoesNotExistFailure`,
//!   `CertIsNullFailure` and `KcerIsNullFailure`. The fake Kcer answers
//!   `get_key_info` at once and returns a fixed signature, not an RSA signature.
//! - `notification_manager_impl.rs`: the 6 tests of the C++ file. The C++ test uses
//!   no notification access handler, so no fake is written for one.
//! - `transcript_builder.rs`: the 20 instances of the C++ file are ported. The two
//!   discard tests each loop over their cases in one Rust test, and the update
//!   tests are one Rust test per case. The two extra tests of the file check the
//!   equality of `Result` and the `prefix_of` helper, which have no C++ test. The
//!   placement-new case of the C++ test is a plain constructor call here.
//! - `editor_helpers.rs`: the 13 cases of `StripWhitespaceTests` are checked in one
//!   Rust test, with the same inputs and expected lengths. Two extra tests check
//!   the range past the end and the punctuation at the ends.
//! - `mediapipe_text_model_executor.rs`: four extra tests of `Execute` with a fake
//!   classifier: an empty input, the categories of one classification, a
//!   cancelled and another classification error, and the check of one
//!   classification. They do not replace the `Execute` test above. Like the C++
//!   method, `execute` does not write `out_status`, and the tests check that the
//!   caller's value is kept.
//!
//! ## Differences from the C++
//!
//! - `TranscriptReceiver::new` takes the task queue as its first parameter. The
//!   C++ constructor gets the task runner from the current sequence.
//! - `TranscriptReceiver`'s retry timer is cancelled in `Drop`.
//! - `TranscriptBuilder` moves a cut that falls inside a UTF-8 sequence back to the
//!   start of that character, because a `String` cannot hold part of one. The C++
//!   `substr` cuts at the byte.
//! - `TachyonClientImpl` reads the response code with `HttpResponseHeaders`. The
//!   C++ raw-string constructor records the `Net.HttpResponseCode2` histogram
//!   when the headers are built from the network service's mojo data. That
//!   histogram is not recorded here, because the mojo traits that build the
//!   headers are not ported in this crate. The date callbacks give no value, and
//!   the immutable cache-control flag is off. The response code does not depend
//!   on them.
//! - The `SSL_SIGN_RSA_PKCS1_*` values in `cert_utils.rs` are the TLS signature
//!   scheme codes of RFC 8446, section 4.2.3. The BoringSSL header is not in the
//!   source tree, so they are not compared with it.
//! - `NotificationManagerImpl::send_inline_reply` takes `&str` and encodes it to
//!   UTF-16, because the trait takes text, not a `std::u16string`.
//! - `ChapsUtilImpl`'s output parameters are not set to null on failure. The
//!   callers only read them on success.
//! - `TachyonClientImpl` truncates the OAuth token at its first NUL byte, as the
//!   C++ `c_str()` does.
//! - The tachyon `SuccessfulRequest` test compares the response bytes with the bytes
//!   of a `TestingMessage` with `int_field` 9999, because the test message is not
//!   ported. It does not parse them.
//! - The chaps and Kcer fakes are not cryptographic. The chaps fake NSS takes the
//!   SHA-1 of a 256-byte modulus that is not an RSA key, and the Kcer fake returns a
//!   fixed signature. The C++ tests check the RSA results with real keys.
//! - `Cert` of this port needs an X.509 certificate. The C++ `CertDoesNotExistFailure`
//!   test passes a null X.509 certificate, which `Cert` cannot hold here. The Rust
//!   test gives the certificate a fake X.509 certificate and the ID {1, 2, 3}, which
//!   the fake Kcer does not hold.
//! - The `Success` test of the Kcer file compares the signature with the output of
//!   the fake Kcer, not with `VerifySignature`. The fake signs only with a held key
//!   and the scheme `RsaPkcs1Sha256`.
//! - The `notification_manager_impl` tests need `chromeos-ash-s4` as a dev-dependency
//!   for the type of the `MultiDeviceSetupClient` callback.
//! - `PredictionModelComponentUpdateListener` loads a model on a background thread
//!   when no observer has given a task runner for the target, as the C++ thread
//!   pool does. When an observer has one, the load runs on that queue, as the C++
//!   posts it to that sequence. Both kinds of load reply on `reply_queue`, the
//!   queue of the calling sequence, through `RemotePoster` or `TaskQueue::post`.
//!   The constructor takes the registry, `reply_queue` and the features as
//!   parameters.
//! - `ClientCertIdentityKcer::acquire_private_key` does not keep the borrow of
//!   the Kcer while the callback runs. When Kcer answers during the call, the
//!   callback runs after the call returns.
//!
//! - `WeeklyTimeInterval::extract_from_dict` returns `None` when the start or end
//!   value is not a dictionary.
//! - `metric_reporting_prefs` treats a non-string list item as the empty string.
//! - The `SEQUENCE_CHECKER` and `base::FeatureList` globals are replaced by values
//!   passed to the constructor, so no global state is used.
//! - The MediaPipe classifier and the TFLite tensor are not libraries here. The
//!   tensor is a `TfLiteTensor` struct with a byte buffer, a byte length, an
//!   offset into the buffer and a shape. Its data is `bytes` bytes from `offset`.
//! - The two fixed-extent checks of the C++ test `ViewsReferToTensorStorage` (a
//!   view of two and of four elements fails for a tensor of three) have no
//!   counterpart: the Rust views have no extent.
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
