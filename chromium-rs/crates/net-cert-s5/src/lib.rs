// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `net/cert` and `net/dns` files of the `net-cert-s5` slice, with
//! their unit tests, for Linux and ChromeOS.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `net/cert/ev_root_ca_metadata.h` and `net/cert/ev_root_ca_metadata.cc` as
//!   [`ev_root_ca_metadata`]
//! - `net/cert/internal/cert_issuer_source_aia.h` and
//!   `net/cert/internal/cert_issuer_source_aia.cc` as
//!   [`cert_issuer_source_aia`]
//! - `net/cert/qwac.h` and `net/cert/qwac.cc` as [`qwac`]
//! - `net/cert/two_qwac.h` and `net/cert/two_qwac.cc` as [`two_qwac`]
//! - `net/dns/dns_udp_tracker.h` and `net/dns/dns_udp_tracker.cc` as
//!   [`dns_udp_tracker`]
//! - `net/dns/public/scoped_res_state.h` and
//!   `net/dns/public/scoped_res_state.cc` as [`scoped_res_state`]
//! - `net/dns/public/resolv_reader.h` and `net/dns/public/resolv_reader.cc` as
//!   [`resolv_reader`]
//! - `net/dns/serial_worker.h` and `net/dns/serial_worker.cc` as
//!   [`serial_worker`]
//!
//! ## Not ported
//!
//! - The compiled-in EV root CA list, `GetEvRootCaMetadata()`, is generated
//!   code. Its declarations are in `net-cert-s4`, as the trait
//!   `CompiledChromeRootStore`, and this crate does not contain the generated
//!   data. [`ev_root_ca_metadata::EVRootCAMetadata::from_generated_metadata`]
//!   is the default constructor, and it reads the list of the store that the
//!   caller passes. [`ev_root_ca_metadata::EVRootCAMetadata::with_instance`]
//!   makes the per-thread singleton from the store given to its first call on a
//!   thread.
//! - The stub functions of `EVRootCAMetadata` in `ev_root_ca_metadata.cc`,
//!   which the preprocessor selects where the platform is not Linux, ChromeOS,
//!   Windows, macOS or Fuchsia, are not ported. They log "Not implemented" and
//!   return false or true. They are not compiled for Linux or ChromeOS.
//! - The BoringSSL types are traits here, because they are not in this slice:
//!   `bssl::ParsedCertificate` is [`cert_issuer_source_aia::ParsedCertificate`],
//!   `bssl::ParsedCertificate::Create` is
//!   [`cert_issuer_source_aia::CertificateParser`],
//!   `bssl::PEMTokenizer` is [`cert_issuer_source_aia::PemTokenizer`],
//!   `bssl::CertIssuerSource` is [`cert_issuer_source_aia::CertIssuerSource`],
//!   `bssl::der::Input` is `&[u8]`, and `bssl::der::Parser` is
//!   [`net_cert_s2::asn1_util::Der`]. The extendedKeyUsage of `qwac` is the
//!   trait [`qwac::ExtendedKeyUsage`].
//! - The signature checks of `TwoQwacCertBinding::VerifySignature` and the
//!   key checks of its SPKI are the trait [`two_qwac::JwsCrypto`]. The ECDSA
//!   conversion and the signature verifier of `crypto::sign` are behind it.
//!   `X509Certificate::CreateFromBuffer` is [`two_qwac::X509CertFactory`].
//! - `ScopedResState` on Apple, FreeBSD, OpenBSD and Fuchsia uses a different
//!   C library call. Those systems are not ported.
//! - The real thread pool of `SerialWorker`. The work runs as a task of the
//!   origin queue, which is what [`serial_worker::QueueThreadPool`] does. Other
//!   `ThreadPool` implementations are allowed, and the origin thread still
//!   runs the reply.
//! - Logging: `LOG(ERROR)`, `LOG(WARNING)` and `DVLOG` are left out. Where the
//!   C++ logs an error, the comment in the Rust says so.
//! - The BoringSSL `CBB_add_asn1_oid_from_text` is written in
//!   [`ev_root_ca_metadata`], from the usual rules for dotted OIDs. It was not
//!   compared with the BoringSSL source, which is not in the source tree.
//! - The `res_state` constants `MAXNS`, `RES_INIT` and `NS_DEFAULTPORT` were
//!   written from glibc's `resolv.h`. They were not compared with a header in the
//!   source tree.
//!
//! ## Tests not ported
//!
//! - `ev_root_ca_metadata_unittest.cc`: `Basic` is not ported. It reads the
//!   generated test data from
//!   `net/data/ssl/chrome_root_store/chrome-ev-roots-test-data-inc.cc`, and
//!   that file is not in the source tree. `AddRemove` is ported in
//!   [`ev_root_ca_metadata`], with an empty list, because the policies it adds
//!   are not in any list.
//! - `cert_issuer_source_aia_unittest.cc`: all 14 tests are not ported:
//!   `NoSyncResults`, `NoAia`, `FileAia`, `OneInvalidURL`, `OneAia`,
//!   `OneFileOneHttpAia`, `OneInvalidOneHttpAia`, `TwoAiaCompletedInSeries`,
//!   `OneAiaHttpError`, `OneAiaParseError`, `TwoAiaCompletedInSeriesFirstFails`,
//!   `TwoAiaCompletedInSeriesSecondFails`, `MaxFetchesPerCert` and
//!   `CertsOnlyCmsMessage`. Each reads certificates from PEM and DER files in
//!   `net/data/cert_issuer_source_aia_unittest/`, and `CertsOnlyCmsMessage`
//!   reads `google.binary.p7b` from the same tree. None of those files is in
//!   the source tree, and the C++ tests build no certificate in code. The
//!   fetcher and the parser are traits, so the tests of the URL handling are in
//!   [`cert_issuer_source_aia`] instead, with a fake fetcher.
//! - `two_qwac_unittest.cc`: 21 of the 25 tests are ported in
//!   [`two_qwac`]. The four that are not are `ValidSignatureRS256`,
//!   `ValidSignaturePS256`, `ValidSignatureES256` and `InvalidSignature`. They
//!   check that a real signature by a real key verifies, or does not, with
//!   `crypto::sign::Verifier`. The builder in the port does not sign, and the
//!   verifier is the trait [`two_qwac::JwsCrypto`], which no implementation in
//!   this slice provides.
//! - `qwac_unittest.cc`: all 19 tests are ported in [`qwac`]. `Has2QwacEku`
//!   reads the extendedKeyUsage OIDs through [`qwac::ExtendedKeyUsage`]. The C++
//!   test builds the certificate with `net::CertBuilder` and parses it with
//!   BoringSSL, and that parsing is not in the test here.
//! - `dns_udp_tracker_unittest.cc`: all 11 tests are ported in
//!   [`dns_udp_tracker`].
//! - `dns/public/resolv_reader_unittest.cc`: `GetNameservers` is ported in
//!   [`resolv_reader`].
//! - `dns/serial_worker_unittest.cc`: all 13 tests are ported in
//!   [`serial_worker`]. The C++ tests block a thread-pool thread on an event.
//!   The port has one thread, so the work runs as a task. The tests that act
//!   while the C++ work is blocked do it from the `on_work` hook of the test
//!   work item, which runs inside `DoWork`.
//!
//! ## Differences from the C++
//!
//! - `DnsUdpTracker` has no global clock. It reads a [`chromium_base::time::Clock`]
//!   that is `Rc<dyn Clock>`, and the default is [`dns_udp_tracker::DefaultTickClock`],
//!   the monotonic clock of the process. Its `now()` is the wall clock, which the
//!   tracker does not read. The UMA histogram is a
//!   [`chromium_base::metrics::Histograms`] that the caller can read.
//! - A count in `DnsUdpTracker::RecordQuery` that does not fit in an `int` is
//!   saturated. The C++ `checked_cast` stops the process. The count is at most
//!   256, so this does not happen.
//! - `EVRootCAMetadata::GetInstance` is a `thread_local` singleton, reached
//!   through [`ev_root_ca_metadata::EVRootCAMetadata::with_instance`], which
//!   takes the store that the object is made from.
//! - `SerialWorker` takes its origin queue as `&'static`, because the back-off
//!   entry borrows the clock of that queue and the posted tasks must be
//!   `'static`. Its hooks are `Rc<dyn SerialWorkerHooks>`, and they run with no
//!   borrow held. A posted task holds a `Weak`, so it does nothing after the
//!   worker is dropped. Dropping the last worker cancels the retry timer, as the
//!   C++ destructor does by destroying `retry_timer_`. `as_weak_ptr` returns a
//!   [`serial_worker::WeakSerialWorker`], which is public here, because the port
//!   has no subclasses.
//! - `GetRetryTimerForTesting` returns whether the retry timer is running, as
//!   [`serial_worker::SerialWorker::retry_timer_is_running`]. The C++ tests only
//!   call `IsRunning` on it.
//! - `WorkItem::FollowupWork` takes the item by `Box<Self>` and passes it back
//!   through the closure, because a Rust closure cannot hold the item and borrow
//!   it at the same time. The C++ default runs the closure at once, and this
//!   trait has no default, so each item writes that itself.
//! - `DCHECK`s are `debug_assert!`s.
//! - `IsLikelySystemdResolved` is true only when the single nameserver is
//!   127.0.0.53:53. The C++ returns false unless `IS_LINUX`. This port has no
//!   operating system check, because it is only for Linux and ChromeOS.
//! - The tests of [`two_qwac`] build minimal DER certificates, which have the
//!   parts that the binding reads, and not `net::CertBuilder` certificates. The
//!   builder's signature is 64 zero bytes, not a signature. The bound
//!   certificates are the same bytes that `BindsTlsCert` digests.
//! - The JSON header of a two-QWAC binding is read with
//!   `chromium_base::value::Value::from_json_with`. The C++ reader also rejects
//!   invalid UTF-8, and this port reports it as the same JSON parsing error.
//! - `TwoQwacCertBinding::parse` takes a `&str` and an [`two_qwac::X509CertFactory`],
//!   where the C++ takes a `string_view` and creates the certificate itself.
//!   The caller must pass UTF-8 text, and every component that is not base64url
//!   is an error in both versions.

pub mod cert_issuer_source_aia;
pub mod dns_udp_tracker;
pub mod ev_root_ca_metadata;
pub mod qwac;
pub mod resolv_reader;
pub mod scoped_res_state;
pub mod serial_worker;
pub mod two_qwac;
