// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `chrome/updater` files (part 2), and of two files of
//! `gpu/command_buffer/service`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `gpu/command_buffer/service/ref_counted_lock.h`, `.cc`: [`ref_counted_lock`].
//! - `gpu/command_buffer/service/memory_cache.h`, `.cc`: [`memory_cache`].
//! - `chrome/updater/ping_persisted_data.h`, `.cc`: [`ping_persisted_data`].
//! - `chrome/updater/ipc/update_service_proxy_impl.h`:
//!   [`update_service_proxy_impl`].
//! - `chrome/updater/ipc/update_service_proxy.h`, `.cc`:
//!   [`update_service_proxy`].
//! - `chrome/updater/certificate_tag.h`, `.cc`: [`certificate_tag`]. The
//!   declarations of `chrome/updater/certificate_tag_internal.h` that the `.cc`
//!   uses are in [`certificate_tag_internal`].
//!
//! ## Not ported
//!
//! - `chrome/updater/certificate_tag.h` and `.cc`: all functions are ported.
//!   The ASN.1 that BoringSSL's `CBS` and `CBB` read and write is done by the
//!   small reader and writer in `certificate_tag_asn1`. The PKCS#7 signature is
//!   not checked here: the code only reads and writes the structure, as the
//!   C++ does.
//! - `chrome/updater/certificate_tag_internal.h`: the `FRIEND_TEST_ALL_PREFIXES`
//!   and `friend` declarations are for the tests, which are in the test module
//!   of this crate.
//! - `gpu/command_buffer/service/ref_counted_lock_for_test.h`, `.cc` are a
//!   test helper that is not in the slice's file list. They are not ported.
//! - `ping_persisted_data.cc`: `DCHECK_CALLED_ON_VALID_SEQUENCE` is not ported.
//! - `update_service_proxy.cc`: `DCHECK_CALLED_ON_VALID_SEQUENCE` is not
//!   ported.
//!
//! ## Tests not ported
//!
//! The C++ files of this crate other than `certificate_tag_unittest.cc` have no
//! unit tests.
//!
//! The following tests of `certificate_tag_unittest.cc` are not ported. They
//! read sample files that are not in the source tree: `signed.exe.gz`,
//! `GUH-untagged.msi`, and the files of the `tagged_msi` directory. The
//! sample files are needed for the input and the expected values.
//!
//! - `CertificateTag.RoundTrip`.
//! - `CertificateTagAreaSizeTest.TestCases`, all 8 instances. They also call
//!   `BinaryWriteTag` and `ReadTag` of `chrome/updater/tag.h`.
//! - `CertificateTagMsiValidateTest.TestCases`, all 3 instances. The `Validate`
//!   helper is not ported: only these instances call it, and they need the
//!   files.
//!
//! The other tests are ported with the same inputs and expected values, in the
//! test module `certificate_tag_unittest`. Each C++ test is one `#[test]`
//! function that runs all of its table entries:
//!
//! - `CertificateTagMsiIsLastInSectorTest`: 16 entries.
//! - `CertificateTagMsiFirstFreeFatEntryTest`: 4 entries.
//! - `CertificateTagMsiEnsureFreeDifatEntryTest`: 8 entries.
//! - `CertificateTagMsiEnsureFreeFatEntriesTest`: 13 entries.
//! - `CertificateTagMsiAssignDifatEntryTest`: 4 entries.
//!
//! Synthetic tests that are not in the C++ file: a PKCS#7 test for setting and
//! replacing the tag, and a PE binary round trip on a synthetic file. They
//! exercise the parser and the writer where the sample files are missing. The
//! MSI parser and writer have no test on a real MSI file, for the same reason.
//!
//! ## Differences from the C++
//!
//! - `NOTREACHED()` in `ping_persisted_data.cc` is a panic in the Rust version,
//!   as it ends the process in the C++.
//! - `RefCountedLock::AssertAcquired` is a `debug_assert!` that checks with
//!   `try_lock`. It cannot tell which thread holds the lock, so a lock held by
//!   another thread also passes.
//! - `MemoryCache` takes the result of `ShouldUseStatefulMemoryPressure` as a
//!   constructor argument, and the `FeatureList` as an argument of the memory
//!   limit methods. The C++ asks for the feature each time. The trace events
//!   are not ported.
//! - `MemoryCache` keys and values are `&[u8]`, as the C++ strings may hold any
//!   bytes.
//! - `RefCountedLock` is a plain struct. Its virtual methods are not virtual
//!   in the Rust version.
//! - `RefCountedLockHelperDrDc::GetScopedDrDcLock` returns `None` where the C++
//!   returns an engaged `std::optional` that holds an `AutoLockMaybe` with no
//!   lock. Both mean that no lock is held.
//! - `UpdateServiceProxy` holds `Rc<dyn UpdateServiceProxyImpl>`. The C++ retry
//!   callbacks also hold the proxy itself, which is not done here, as the
//!   proxy has no state other than the implementation.
//! - `PEBinary` and `MSIBinary` own a copy of the file. The C++ keeps pointers
//!   into the buffer that the caller passed.
//! - The C++ `CHECK`s of `certificate_tag.cc` are `None` results in the Rust
//!   version, not process ends. This covers the size checks in `SetTag` and in
//!   `BuildBinary`, and the failed reads of a sector or a directory entry.
//! - Where the C++ reads past the end of a buffer, or follows a chain of sectors
//!   without an end, the Rust version fails the parse. A count or a size read
//!   from the file is checked against the size of the file before it decides
//!   how much memory is used or how long a loop runs.
//! - Where the C++ `ReadStream` returns an empty vector after a failed read, the
//!   Rust version returns `None`, and the parse fails.
//! - `MSIBinary::SetTag` returns `Some` of an empty vector when the signedData
//!   is shorter than one 4096-byte sector. The C++ returns an engaged optional
//!   with an empty vector in that case.
//! - The DER reader accepts high tag numbers up to 2^17 - 1 only. It rejects
//!   indefinite lengths and non-minimal lengths, as BoringSSL does.

pub mod memory_cache;
pub mod ping_persisted_data;
pub mod ref_counted_lock;
pub mod update_service_proxy;
pub mod update_service_proxy_impl;

pub mod certificate_tag;
pub mod certificate_tag_internal;

mod certificate_tag_asn1;

#[cfg(test)]
mod certificate_tag_unittest;
