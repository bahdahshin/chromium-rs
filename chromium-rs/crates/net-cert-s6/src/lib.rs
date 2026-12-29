// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files, with their `.h` and `.cc` files:
//!
//! - `net/cert/crl_set`: [`crl_set`], with the data of
//!   `net/cert/cert_verify_proc_blocklist.inc` in [`cert_verify_proc_blocklist`].
//! - `net/cert/internal/revocation_checker`: [`revocation_checker`].
//! - `net/websockets/websocket_inflater`: [`websocket_inflater`].
//! - `net/cookies/cookie_monster_change_dispatcher`:
//!   [`cookie_monster_change_dispatcher`].
//! - `net/cookies/cookie_monster_netlog_params`:
//!   [`cookie_monster_netlog_params`].
//!
//! Every function and constant of these files is ported. The C++ `.cc` files are
//! complete; the rows of `PORTED.tsv` say where each one went.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `net/cert/crl_set.cc`: the `TRACE_EVENT0` tracing is left out. The
//!   little-endian static assertion is not needed, because the header is read
//!   with `from_le_bytes` on every platform.
//! - `net/cert/cert_verify_proc_blocklist.inc.h`, a header that is missing from
//!   the tree: its data is the `.inc` file in the source tree, copied in
//!   [`cert_verify_proc_blocklist`].
//! - `net/cert/internal/revocation_checker.cc`: the `LOG(ERROR)` messages about a
//!   missing `CertNetFetcher` are left out, since no logging is ported.
//! - `net/cert/internal/revocation_checker.cc` and `.h`: the BoringSSL `pki`
//!   functions are not in any crate. They are taken through [`ParsedCertificate`],
//!   [`ParsedDistributionPoint`], [`RevocationBackend`], [`CertErrorSink`],
//!   [`CertPathErrors`] and [`VerifyCertificateChainDelegate`], which the caller
//!   implements. The error catalogue has the three errors that this file adds:
//!   [`RevocationCertError`].
//! - `net/websockets/websocket_inflater.cc`: zlib is not ported. A zlib stream
//!   is taken through [`websocket_inflater::ZlibStream`], and its creation
//!   through [`websocket_inflater::ZlibBackend`]. The constants `Z_OK`,
//!   `Z_STREAM_END`, `Z_STREAM_ERROR`, `Z_BUF_ERROR`, `Z_VERSION_ERROR`,
//!   `Z_NO_FLUSH` and `Z_SYNC_FLUSH` are zlib's documented values. They were not
//!   compared with the zlib header, which is not in the source tree.
//! - `net/cookies/cookie_monster_change_dispatcher.h`: the `CookieMonster` class
//!   (`net/cookies/cookie_monster.h`) is not in any crate. The dispatcher takes
//!   the services it reads from it through [`DispatchContext`]: the domain keys
//!   (the eTLD+1 lookup, which needs the registry data), the cookie access
//!   delegate, and the `IncludeForRequestURL` check of a cookie.
//! - `net/cookies/cookie_monster_change_dispatcher.cc`: `task_runner_` and
//!   `THREAD_CHECKER` are not needed. `Rc` and `RefCell` are not `Send`, so the
//!   subscriptions stay on one thread, as the C++ checks.
//!
//! ## Tests not ported
//!
//! In `net/cert/crl_set_unittest.cc`, these are not ported:
//!
//! - `CertVerifyProcTest.CRLSetIncorporatesStaticBlocklist`: it imports the
//!   DigiNotar certificates from `net/data/ssl/certificates`, which is not in the
//!   source tree, and it tests the static block list through the set.
//! - `CRLSetTest.BlockedSubjects`: it reads `crlset_by_root_subject.raw` and
//!   `root_ca_cert.pem` from the test data, which are not in the source tree.
//! - `CRLSetSerialStorageTest.ParseDoesNotCrash`, a `FUZZ_TEST`: it needs the
//!   fuzztest framework and the seed corpus in `net/data/fuzzer_data`, which are
//!   not in the source tree.
//!
//! Ported are `CRLSetTest.Parse`, `CRLSetTest.BlockedSPKIs`, `CRLSetTest.Expired`,
//! and, each for the legacy and the compact storage,
//! `CRLSetSerialStorageTest.ParseAndCheckSerial`,
//! `TruncatedSerialListRejected`, `SerialLengthsAroundInlineLimit` and
//! `ForTestingHonoursStorage`.
//!
//! In `net/cert/internal/revocation_checker_unittest.cc`, none of the 11 tests
//! is ported: `RevocationChecker.NoRevocationMechanism`, `ValidCRL`, `RevokedCRL`,
//! `CRLDelegateChecksSignatureAlgorithm`, `CRLRequestFails`, `CRLNonHttpUrl`,
//! `SkipEntireInvalidCRLDistributionPoints`,
//! `SkipUnsupportedCRLDistPointWithNonUriFullname`,
//! `SkipUnsupportedCRLDistPointWithReasons`,
//! `SkipUnsupportedCRLDistPointWithCrlIssuer` and
//! `OCSPDelegateChecksSignatureAlgorithm`. They build certificates and
//! revocation responses with the BoringSSL test builders in `net/test`, parse them
//! with BoringSSL's `bssl::ParsedCertificate`, and use the gMock fetcher. None of
//! these is in any crate, so the port has no certificate parser to run them with.
//!
//! `net/websockets/websocket_inflater_test.cc` is not in this slice's test list.
//! Its tests inflate data that zlib compressed, which the port does not have.
//!
//! ## Differences from the C++
//!
//! - The global feature state is passed in: [`crl_set::CrlSet::parse`] and the
//!   other constructors take a `FeatureList`, and so does
//!   [`websocket_inflater::WebSocketInflater::initialize`].
//! - The C++ `Time::Now()` and `TimeTicks::Now()` come from a `Clock`:
//!   [`crl_set::CrlSet::is_expired`] and [`revocation_checker`] take one.
//! - The SHA-256 of a subject or of an SPKI is computed with a `Primitives` from
//!   `crypto-s1`. [`crl_set::CrlSet::check_subject`] and the testing constructors
//!   take one.
//! - [`crl_set::CrlSet::parse`] converts a NotAfter value outside the `u64` range
//!   by saturating.
//! - The CRL set serial lists are `Vec<u8>`, not strings. A digest or serial is
//!   binary data and is not converted with lossy UTF-8.
//! - The subscriptions of the cookie dispatcher are linked in an
//!   `Rc<RefCell<_>>` map. A callback runs with no borrow held, so it may add or
//!   remove subscriptions. An added subscription is called for the change that is
//!   being dispatched, as with the C++ list. A removed one is not called after it
//!   is removed.
//! - [`websocket_inflater::WebSocketInflater::get_output`] returns an owned
//!   `IOBufferWithSize`, built with the size of the output. The C++ shrinks a
//!   buffer of the requested size. It does not allocate the requested size
//!   before the data is there. The input queue copies the first block it
//!   inflates, where the C++ keeps a view of it.
//! - The decompression time is measured with `std::time::Instant`.
//! - `kMaxRevocationLeafUpdateAge` and `kMaxRevocationIntermediateUpdateAge` are
//!   the functions [`revocation_checker::max_revocation_leaf_update_age`] and
//!   [`revocation_checker::max_revocation_intermediate_update_age`].
//! - `kMaxRevocationLeafUpdateAge` and `kMaxRevocationIntermediateUpdateAge` are
//!   the functions [`revocation_checker::max_revocation_leaf_update_age`] and
//!   [`revocation_checker::max_revocation_intermediate_update_age`].
//! - When the inflater is not initialized, it returns
//!   `Z_STREAM_ERROR`.

pub mod cert_verify_proc_blocklist;
pub mod cookie_monster_change_dispatcher;
pub mod cookie_monster_netlog_params;
pub mod crl_set;
pub mod revocation_checker;
pub mod websocket_inflater;

#[cfg(test)]
mod crl_set_unittest;

pub use cookie_monster_change_dispatcher::DispatchContext;
pub use revocation_checker::{
    CertErrorSink, CertPathErrors, ParsedCertificate, ParsedDistributionPoint, RevocationBackend,
    RevocationCertError, VerifyCertificateChainDelegate,
};
