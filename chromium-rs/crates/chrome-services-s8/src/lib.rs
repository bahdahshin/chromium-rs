// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the chrome-services slice 8: `chrome/services/file_util`
//! (single-file zstd extractor), `chrome/services/sharing` (WebRTC network
//! manager, mDNS adapter, Nearby WebRTC medium and scheduled executor),
//! `chrome/updater/ipc` (POSIX update service dialer) and `net/cert`
//! (coalescing certificate verifier and CT objects extractor).
//!
//! The per-function mapping is in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `net/cert/coalescing_cert_verifier.cc`: `Request::net_log` is not kept.
//!   `CertVerifier::verify` gives out a `Box<dyn Request>` with no lifetime
//!   (`net_cert_s1`), and a `NetLogWithSource` borrows its `NetLog`. So the
//!   NetLog end events of a job and a request, and their parameters, are not
//!   emitted. The begin events and the request-to-job event are.
//! - The mojo interfaces (`P2PSocketManager`, `MdnsResponderFactory`,
//!   `IceConfigFetcher`, `WebRtcSignalingMessenger`, and the single-file
//!   extractor listener) are not bound here. The ported code calls them
//!   through traits, and the mojo layer implements those traits.
//!
//! ## Tests not ported
//!
//! From `net/cert/ct_objects_extractor_unittest.cc`: every test is ported. The
//! test data is that of `net/test/ct_test_util.cc` and of the PEM files of
//! `net/data/ssl/certificates`.
//!
//! From `chrome/services/sharing/nearby/platform/webrtc_test.cc`:
//!
//! - `GetMessenger_StartAndStopReceivingMessages`: it is `DISABLED_` in the
//!   C++ (flaky, crbug.com/40730139), so it does not run on Linux there either.
//!
//! From `chrome/updater/ipc`, which this slice covers only in part:
//!
//! - `update_service_dialer_win_unittest.cc` tests `update_service_dialer_win.cc`,
//!   which is compiled only for Windows. Not ported.
//! - `ipc_security_posix_unittest.cc` tests `ipc_security`, which is in
//!   `chrome-updater-s1`, not in this slice. Not ported here.
//!
//! ## Differences from the C++
//!
//! - WebRTC (`PeerConnectionInterface`, `PeerConnectionObserver`,
//!   `NetworkManagerBase`, `AsyncDnsResolver`) is not in this tree. The
//!   WebRTC types are traits and mirror enums, and the caller implements them.
//! - The threads of the Nearby medium are the trait `ChromeThread`, whose
//!   `run_and_wait` runs a task on its thread and returns when it has run. The
//!   C++ posts the two initializations and waits on a latch; the Rust does the
//!   same wait with `run_and_wait`. The network and signaling threads are
//!   started, and then the peer connection factory is made.
//! - The listener pipe of the signaling messenger is the traits
//!   `ListenerPipeFactory`, `PendingRemoteListener` and
//!   `PendingIncomingListener`. The bind of the pending receiver runs on the
//!   messenger's task runner, as in the C++.
//! - `base::File` is the trait `ZstdFile`. `StdFile` adapts a `std::fs::File`.
//! - libzstd is not in this crate. The streaming decoder is the trait
//!   `ZstdDecoder`. Its tests use a stand-in decoder that knows the two frames
//!   of the C++ tests, so the extraction logic is tested but real zstd
//!   decoding is not.
//!   A decoder call that neither consumes input nor produces output is a
//!   generic error here, so the loop ends.
//! - `base::Time`, `TimeDelta` and `TimeTicks` come from `chromium_base`.
//!   `TimeTicks::now` does not exist there, so a local clock is used.
//! - `ScheduledExecutor` ids are `UnguessableToken`s in the C++. Here they are
//!   a counter, which is unique for the life of the executor.
//! - The threads of the scheduled executor are the trait `TimerTaskRunner`.
//!   Cancellation is `Send + Sync`, and the tasks are `Send`, because the
//!   executor can be cancelled from other threads, as in the C++ tests.
//! - `CoalescingCertVerifier` is single-threaded (it holds `Rc` and
//!   `RefCell`). The observer notifications, which can come from other threads,
//!   only set an atomic generation, and the verifier applies it when a
//!   verification starts. NetLog end events and their parameters are not
//!   emitted, for the reason given above.
//! - `IpcNetworkManager` keeps the `NetworkManagerBase` and the WebRTC address
//!   helpers behind traits. `webrtc::IPAddress` is `net::IPAddress`, and the
//!   mojo address conversion keeps the same bytes.
//! - `MdnsResponderAdapter` ignores the announcement and goodbye flags, as the
//!   C++ does. A disconnected responder gives an empty name or `false` at once.
//! - `ConnectMojo` retries are posted through the trait method `post_delayed`,
//!   and the dialer is an `Rc`, which the posted retry keeps alive.
//! - `WebRtcMedium` locks nothing: the medium runs on one task runner. The
//!   default country code is a closure, in place of the ICU locale.
//!   `CreatePeerConnection` with options is `NOTIMPLEMENTED()` in the C++ and
//!   does nothing here.
//! - `WebRtcSignalingMessengerImpl::SendMessage` passes the message bytes to
//!   the trait `SignalingMessengerRemote::send_message` unchanged. The mojo
//!   `string` type is UTF-8, so the mojo layer of that trait decides what
//!   happens to bytes that are not UTF-8, as the C++ mojo layer does.
//! - `PeerConnectionObserverWrapper` holds its observer as an `Rc`, not as a
//!   raw pointer. The wrapper keeps the observer alive while it forwards to it.
//! - The CT objects extractor reads DER with a local CBS-like reader, which
//!   refuses high tag numbers and indefinite or non-minimal lengths, as the
//!   BoringSSL CBS reader does for these inputs.
//! - `net/cert/ct_serialization.cc` and `net/cert/ct_log_verifier.cc` are in no
//!   slice. The functions that the extractor and its tests need are ported in
//!   `net::cert::ct_serialization` and `net::cert::ct_log_verifier`:
//!   `DecodeSCTList`, `DecodeSignedCertificateTimestamp`, `DecodeDigitallySigned`,
//!   the encoders of a signed entry and of the signed data of an SCT,
//!   `CTLogVerifier::Create` and `CTLogVerifier::Verify`. Not ported:
//!   `EncodeTreeLeaf`, `EncodeTreeHeadSignature`, and the tree-head and Merkle
//!   proof checks of `CTLogVerifier`.
//! - The key of `CTLogVerifier::Create` is read from its DER
//!   SubjectPublicKeyInfo. An RSA key of at least 2048 bits, or an EC key on
//!   P-224, P-256, P-384 or P-521, is accepted. Any other key gives `None`. The
//!   points and moduli are not checked for validity, which is the verifier's job.
//! - The signature check is the trait `Verifier`. The CT tests use a fake that
//!   accepts exactly one signature, for one key, kind and signed input. The
//!   signed input that the tests expect is written from RFC 6962 in the test
//!   module, not with the port's encoder. So the tests show that the SCT fields
//!   and the signed bytes are assembled as RFC 6962 says. They do not show that
//!   an ECDSA signature is valid.
//! - The job latency histograms are described by `TimesHistogram` in
//!   `coalescing_cert_verifier`, with the range and the bucket count of the C++
//!   macro. The `Histograms` stand-in of `chromium_base` keeps only the samples,
//!   so the range and the bucket count are not applied when a sample is recorded.

pub mod file_util;
pub mod net;
pub mod sharing;
pub mod updater;
