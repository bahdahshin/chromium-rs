// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `services/network`, slice 2.
//!
//! C++ files covered:
//! - `services/network/data_remover_util.{h,cc}`
//! - `services/network/is_browser_initiated.h`
//! - `services/network/enterprise/encryption/encrypted_cache_file.{h,cc}`
//! - `services/network/enterprise/encryption/encrypted_backend_file_operations.{h,cc}`
//! - `services/network/enterprise/encryption/encrypted_backend_file_operations_factory.{h,cc}`
//! - `services/network/enterprise/encryption/os_crypt_cache_encryption_delegate.{h,cc}`
//! - `services/network/device_bound_session_service_delegate.{h,cc}`
//! - `services/network/ssl_private_key_proxy.{h,cc}`
//! - `services/network/keepalive_statistics_recorder.{h,cc}`
//! - `services/network/http_auth_cache_proxy_copier.{h,cc}`
//! - `services/network/http_server_properties_pref_delegate.{h,cc}`
//! - `services/network/observer_wrapper.h`
//! - `services/network/public/cpp/cert_verifier/mojo_cert_verifier.{h,cc}`
//! - `services/network/public/cpp/client_hints.{h,cc}`
//! - `services/network/public/cpp/crash_keys.{h,cc}`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//! - `services/network/http_server_properties_pref_delegate.h`: the
//!   `net::HttpServerProperties::PrefDelegate` trait is not implemented. The
//!   trait returns a reference to the stored `Dict`, and the pref service returns
//!   an owned `Dict`, so `get_server_properties` returns a copy instead.
//!
//! ## Tests not ported
//! The C++ tests of the files above are ported, except as follows. None of the
//! tests is left out for another reason.
//! - `device_bound_session_service_delegate_unittest.cc`: all five
//!   `DeviceBoundSessionServiceDelegateTest` tests are ported. The certificate
//!   of `SelectClientCertificate_CertSelected` is a stand-in, see below.
//! - `public/cpp/cert_verifier/mojo_cert_verifier_unittest.cc`: all nine
//!   `MojoCertVerifierTest` tests are ported. The certificate is a stand-in too.
//!
//! The tests of the other ported files are ported: `data_remover_util_unittest.cc`,
//! `encrypted_cache_file_unittest.cc` (all 21 tests), `enterprise/encryption/os_crypt_cache_encryption_delegate_unittest.cc`,
//! `keepalive_statistics_recorder_unittest.cc`, `public/cpp/client_hints_unittest.cc`
//! and `ssl_private_key_proxy_unittest.cc`. The crate adds a few tests of its own.
//! `chunked_encryptor_unittest.cc` is in `services-network-s1`.
//!
//! ## Differences from the C++
//! - The C++ reads the public suffix list from a global. `bind_does_url_match_filter`
//!   takes it as an `Rc<dyn SuffixSet>`.
//! - The C++ `EncryptedCacheFile` keeps a `ChunkedEncryptor`. Here the file keeps
//!   the `EncryptionContext`, and builds a `ChunkedEncryptor` for each operation.
//!   This keeps the file free of borrows, so that it can be boxed as a
//!   `CacheFile`.
//! - The primitives, the AEAD library, the random bytes and the histograms are
//!   passed in through `CryptoDeps`, as `Rc`s, not from globals.
//! - Histograms are recorded through `chromium_base::metrics::Histograms`, which
//!   has no histogram kinds. Each C++ histogram name is used by one kind only,
//!   so the names keep the kinds apart.
//! - Offsets are computed with wrapping arithmetic, as the C++ `int64_t` and
//!   `size_t` mix does. Chunk indices keep the low 32 bits, as the C++ `uint32_t`
//!   conversion does. Keepalive counters use wrapping arithmetic too.
//! - `IsBrowserInitiated` is a newtype. It does not convert implicitly to `bool`.
//! - The `EncryptedCacheFile` tests use a fake AEAD and a fake HKDF, because the
//!   workspace has no AES-GCM-SIV implementation. They use the real
//!   `BasicCacheFile` on files in a temporary directory. The expected sizes,
//!   plaintext, offsets and histogram buckets are the C++ values. The ciphertext
//!   bytes are not. `LargeSequentialWrite` and `TruncateLargeFile` write a fixed
//!   byte pattern where the C++ uses `base::RandBytes`.
//! - `EncryptedCacheFile` is generic over the AEAD library, which must be
//!   `'static` because the file is boxed.
//! - The mojom `Encryptor` is a plain struct and is not the components
//!   `os_crypt` `Encryptor`. `OSCryptCacheEncryptionDelegate` takes a
//!   `CacheEncryptor` trait from the caller, which converts the mojom value and
//!   decrypts. A null encryptor cannot be built in Rust, so C++ null checks are
//!   not needed.
//! - `OSCryptCacheEncryptionDelegate` runs its pending callbacks from a `Vec`
//!   after all borrows end. A second `Init` after the provider was lost fails
//!   with `ERR_FAILED`. The C++ code would call an unbound remote there.
//! - `OSCryptCacheEncryptionDelegate` gets its trivial file operations fallback
//!   from a `FileSystem` passed in by the caller. The C++ code gets it from the
//!   platform.
//! - `SSLPrivateKeyProxy` is held in an `Rc`. Each pending sign call holds the
//!   proxy alive, as the C++ `scoped_refptr` does.
//! - `DeviceBoundSessionServiceDelegate` takes its task queue and its certificate
//!   conversions as parameters (`CertificateTypemaps`), because the workspace has
//!   no certificate typemap. Its tests use a stand-in certificate that holds the
//!   DER bytes of the mojom form, and compare those bytes. No X.509 parser is in
//!   the workspace, so `ok_cert.pem` is not read.
//! - `ObserverWrapper` takes a `Remote` and an optional fallback `Rc`, which is
//!   the C++ `ptr_` without the raw pointer. `get()` returns an `ObserverPtr`:
//!   the bound remote, whose calls are posted, or the fallback, which is called
//!   at once. `operator->` and `operator*` are `observer()`, which panics when
//!   there is no observer, as the C++ `CHECK` does.
//! - `MojoCertVerifier` has `Rc<RefCell<CertVerifyResult>>` as its result type,
//!   because the result is written after `verify` returns. A `Request` must be
//!   `Send`, but the mojo bindings are single-threaded, so each request's receiver
//!   is kept in a thread-local table, and the request holds only its key.
//!   Dropping a request on another thread does not cancel it. `flush_for_testing`
//!   runs all posted tasks until idle, not only the messages of one pipe.
//! - `MojoCertVerifier` takes certificate and SCT conversions from the caller
//!   (`MojoCertTypemaps`). A certificate that does not parse is treated as
//!   absent. The mojo verifier tests use a stand-in certificate, which holds the
//!   DER bytes they send, and an identity digest for the request key, not
//!   SHA-256. The tests compare the bytes that cross the mojom boundary.
//! - `client_hints` takes the header as `&[u8]`, not as a `std::string`.
//! - The network crash key is allocated once for each thread that uses it, and
//!   is kept in a thread-local cell, not once for the process. The crash key
//!   implementation of this workspace is thread-local too.
//! - `ObserverWrapper::new` takes `None` for a pending remote that is not valid.
//!   A `PendingRemote` cannot be checked for validity here, so every `Some` is
//!   treated as bound, where the C++ checks `is_bound()`.
//! - `MojoCertVerifier` holds its observers weakly, so an observer that is
//!   dropped without being removed is forgotten. The C++ list holds raw
//!   pointers, and the caller must remove each observer.

pub mod client_hints;
pub mod crash_keys;
pub mod data_remover_util;
pub mod device_bound_session_service_delegate;
pub mod enterprise;
pub mod http_auth_cache_proxy_copier;
pub mod http_server_properties_pref_delegate;
pub mod is_browser_initiated;
pub mod keepalive_statistics_recorder;
pub mod mojo_cert_verifier;
pub mod observer_wrapper;
pub mod ssl_private_key_proxy;
