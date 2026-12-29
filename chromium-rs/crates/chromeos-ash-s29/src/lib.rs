// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `chromeos/ash/components` attestation, boca and desks
//! storage files.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `chromeos/ash/components/attestation/attestation_flow.{h,cc}`, with
//!   `attestation_flow_unittest.cc` (all 24 TEST_F cases, the death test
//!   included): modules [`attestation_flow`] and `attestation_flow_unittest`.
//! - `chromeos/ash/components/attestation/attestation_flow_integrated.{h,cc}`,
//!   with `attestation_flow_integrated_unittest.cc` (13 of its 14 cases): module
//!   [`attestation_flow_integrated`].
//! - `chromeos/ash/components/attestation/attestation_flow_factory.{h,cc}` (no
//!   unit test): module [`attestation_flow_factory`].
//! - `chromeos/ash/components/boca/babelorca/transcript_sender_rate_limiter.{h,cc}`,
//!   with `transcript_sender_rate_limiter_unittest.cc` (5 tests): module
//!   [`transcript_sender_rate_limiter`].
//! - `chromeos/ash/components/boca/babelorca/transcript_sender_impl.{h,cc}`, with
//!   `transcript_sender_impl_unittest.cc` (all TEST and TEST_P cases, one
//!   for each parameter): module [`transcript_sender_impl`].
//! - `chromeos/ash/components/boca/babelorca/tachyon_registrar.{h,cc}`, with
//!   `tachyon_registrar_unittest.cc` (2 tests): module [`tachyon_registrar`].
//! - `chromeos/ash/components/boca/receiver/get_kiosk_receiver_request.{h,cc}`,
//!   with `get_kiosk_receiver_request_unittest.cc` (5 tests): module
//!   [`get_kiosk_receiver_request`].
//! - `chromeos/ash/components/boca/receiver/update_kiosk_receiver_state_request.{h,cc}`,
//!   with `update_kiosk_receiver_state_request_unittest.cc` (7 tests): module
//!   [`update_kiosk_receiver_state_request`].
//! - `chromeos/ash/components/desks_storage/desk_sync_service_provider.{h,cc}`
//!   (no unit test): module [`desk_sync_service_provider`].
//!
//! ## Not ported
//!
//! Nothing in the files of this crate is left out.
//!
//! ## Tests not ported
//!
//! - `attestation_flow_integrated_unittest.cc`, `GetCertificateFailedInvalidProfile`:
//!   it casts a proto value, `CAST_CERTIFICATE`, that is not an
//!   `AttestationCertificateProfile`. The Rust enum has no such value, and
//!   `to_proto_profile` covers every variant, so the case cannot be built.
//!
//! ## Differences from the C++
//!
//! - The attestation daemon. `AttestationClient::Get()` is the trait
//!   [`attestation_flow::FlowAttestationClient`], with only the calls that the
//!   flows make. A flow gets its client, its task queue, its clock, its
//!   histograms and the cryptohome id of an account in one [`attestation_flow::FlowEnv`].
//! - The proto messages of `interface.proto` and `attestation_ca.proto` are plain
//!   structs in [`attestation_flow::messages`], because those files are not in the
//!   tree. Fields that hold binary data are `Vec<u8>`: the PCA requests and
//!   responses, the device setup `id` and `content_binding`. The PEM chain is a
//!   `String`.
//! - Statuses are the `AttestationStatus` of `chromeos-ash-s14`, which has the
//!   proto status numbers. The C++ `STATUS_UNEXPECTED_DEVICE_ERROR` and
//!   `STATUS_NOT_AVAILABLE` are not in the tree. The fake in the tests uses
//!   `STATUS_DBUS_ERROR` where the C++ fake uses those. The flows only compare
//!   with success and with `STATUS_INVALID_PARAMETER`, so the flows do the same.
//! - `AttestationFlowIntegrated::new` takes the value of the `attestation-server`
//!   switch, not the command line. [`attestation_flow_integrated::aca_type_from_switch_value`]
//!   gives the ACA type of that value, as `GetConfiguredACAType` does.
//! - The C++ `DCHECK` for `DEVICE_SETUP_CERTIFICATE` without profile data is a
//!   `debug_assert`. Without that data, the port calls the callback with
//!   `UnspecifiedFailure`. The C++ `DCHECK` for an empty key name is a `debug_assert`.
//! - The retries use [`chromium_base::task::TaskQueue::post_delayed`] and
//!   `FlowEnv::clock`, in place of `SingleThreadTaskRunner::PostDelayedTask` and
//!   `TimeTicks::Now()`.
//! - `base::WeakPtr`. The callbacks hold `Weak` handles of the flow. When the flow
//!   is gone, a callback is dropped without running, as a weak-bound C++ callback
//!   does not run.
//! - `UmaHistogramExactLinear` in `GetCertificate`'s reply. The maximum
//!   `AttestationStatus_MAX + 1` is in `interface.proto`, which is not in the tree,
//!   so the sample is recorded as it is, with no clamping.
//! - `ProfileToAttestationProtoEnum` returns the proto profile for every
//!   `AttestationCertificateProfile`. Its error branch cannot be reached with
//!   the Rust enum, and `ToAcaType` has no such branch for `PrivacyCaType` either.
//! - `IsAttestationPrepared` of the C++ `AttestationClient` is a local function
//!   in `attestation_flow`, since the trait in `chromeos-ash-s14` uses string keys.
//! - `AttestationFlowFactory::get_fallback` returns `None` when there is no proxy
//!   and no fallback yet. `get_default` returns the flow as `&dyn AttestationFlow`.
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE`, `LOG` and `VLOG` calls are not ported.
//! - `base::ReplaceStringPlaceholders` is `replace_placeholders` in
//!   `get_kiosk_receiver_request`, with the non-strict rules of the C++: a
//!   placeholder without a substitution gives nothing, and `$$` gives `$`.
//! - `DeskSyncServiceProvider::Get()` returns an `Rc` of the registered
//!   provider. The registration is per thread and is a guard, which keeps no
//!   reference to the provider.
//! - Ownership. The C++ raw pointers to the sender, the registrar's authed client
//!   and the request data provider are `Rc` handles. Callbacks hold `Weak`
//!   handles, so that a callback whose object is gone does nothing, as a
//!   `WeakPtr` does.
//! - Timers and posted tasks use [`chromium_base::task::TaskQueue`]. The
//!   constructors of the rate limiter and of the sender take the queue. The
//!   sender also takes a [`chromium_base::token::Random`] for the message ids,
//!   since `base::Uuid::GenerateRandomV4()` is random.
//! - The thread pool of `TranscriptSenderImpl::SendTranscriptionUpdate` is
//!   replaced by building the request at once and posting the send to the queue.
//! - `media::SpeechRecognitionResult` is the trait `SpeechRecognitionTranscript`
//!   (sender) or `FinalResult` (rate limiter), since the type is in no crate.
//! - `TachyonRegistrar::GetTachyonToken()` returns `Vec<u8>`, not `String`:
//!   the token is binary data. The proto field is bytes.
//! - The text of a transcript part is a proto string. Its bytes are converted
//!   with `String::from_utf8_lossy`, so bytes that are not UTF-8 are replaced by
//!   U+FFFD in the message.

pub mod desk_sync_service_provider;
pub mod get_kiosk_receiver_request;
pub mod tachyon_registrar;
pub mod transcript_sender_impl;
pub mod transcript_sender_rate_limiter;
pub mod update_kiosk_receiver_state_request;

pub mod attestation_flow;
pub mod attestation_flow_factory;
pub mod attestation_flow_integrated;

#[cfg(test)]
mod attestation_flow_integrated_unittest;
#[cfg(test)]
mod attestation_flow_unittest;
