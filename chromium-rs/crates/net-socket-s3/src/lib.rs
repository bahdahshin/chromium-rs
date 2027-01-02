// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these files of Chromium's `net/`:
//!
//! - `net/socket/socket_bio_adapter.h` and `.cc`
//! - `net/socket/stream_attempt.h` and `.cc`
//! - `net/log/net_log_heavily_redacted_allowlist.h`
//! - `net/server/http_server_response_info.h` and `.cc`
//! - `net/base/address_map_cache_linux.h` and `.cc`
//! - `net/base/directory_lister.h` and `.cc`
//! - `net/base/logging_network_change_observer.h` and `.cc`
//! - `net/base/module/net_module.h` and `.cc`
//! - `net/base/upload_bytes_element_reader.h` and `.cc`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The BoringSSL calls of `SocketBIOAdapter::BIOMethod()`: `BIO_meth_new`,
//!   `BIO_meth_set_write`, `BIO_meth_set_read` and `BIO_meth_set_ctrl` are the
//!   [`socket_bio_adapter::BioMethodRegistrar`] trait, which the binding implements.
//!   The table itself is `socket_bio_adapter::build_bio_method`. The binding also
//!   does `BIO_clear_retry_flags`, the `BIO_get_data` lookup and the
//!   `BIO_CTRL_FLUSH` compare, which are in the C++ wrappers.
//! - The traffic annotation proto text of `socket_bio_adapter.cc`.
//! - `perfetto::Flow` and the trace writer of `stream_attempt.h`. Perfetto is not
//!   ported. The track is kept as [`stream_attempt::TraceTrack`], its uuid.
//! - `StreamAttemptParams::from_http_network_session` gives `None` for the SSL client
//!   context, the socket performance watcher factory and the network quality estimator:
//!   `HttpNetworkSession` of this port holds none of the three.
//! - `NetworkQualityEstimator` is a marker trait, `stream_attempt::NetworkQualityEstimator`,
//!   because the C++ class is not ported. It has no methods yet.
//! - The `VLOG(1)` lines of `logging_network_change_observer.cc`.
//! - ICU collation of file names in `directory_lister.cc`: the comparison is a parameter.
//!
//! ## Tests not ported
//!
//! - None. Every `TEST` and `TEST_F` of the unittests named above has a Rust
//!   test with the same name, and the fake socket of `socket_bio_adapter_unittest.cc`
//!   is replaced by the one in `socket_bio_adapter_tests.rs`, and each of the 12
//!   `TEST_P` cases runs with and without read-if-ready. `stream_attempt` and
//!   `logging_network_change_observer` have no C++ unittest.
//!
//! ## Differences from the C++
//!
//! - `UploadBytesElementReader` takes the length of the read from the length of
//!   the slice it is given, not from a separate `buf_length` argument.
//! - `NetModule` keeps its resource provider in a `static` `Mutex`, one for the
//!   process as in the C++. A function pointer can be shared between threads.
//! - Resources are `Rc<[u8]>` in place of `scoped_refptr<RefCountedMemory>`.
//! - Header names and values, and the serialized response, are bytes.
//! - `SocketBIOAdapter` takes its task queue in the constructor. The C++ uses the
//!   current default task runner. Its delegate is held as a `Weak` reference.
//! - `DirectoryLister` runs the listing on a `std::thread`, and posts each result
//!   back to the origin task queue. File names are ordered by a comparison that the
//!   caller gives, because ICU collation is not ported.
//! - `StreamAttempt` is a struct with a `StreamAttemptImpl` trait for the C++
//!   virtual methods. Its params hold the five pointers of the C++ struct: the
//!   client socket factory, the SSL client context, the socket performance watcher
//!   factory, the network quality estimator and the NetLog.
//!   `StreamAttempt::new` has no trace track, so `track()` is `None` there. The
//!   C++ always has one: `StreamAttempt::new_with_track` gives it.
//! - `AddressMapCacheLinux::GetAddressMapCacheLinux` is the trait
//!   `address_map_cache_linux::AddressMapCacheLinuxOwner`, which this crate adds.
//!   The Rust trait `AddressMapOwnerLinux` of `net-base-s2` has no such method.
//! - `LoggingNetworkChangeObserver` shares its state with the observer lists through
//!   `Rc`. The NetLog must be `'static`.
//! - `HeavilyRedacted` allowlist: the entries are kept in the order of the C++
//!   source, which is not sorted, and searched with `contains`.

pub mod address_map_cache_linux;
pub mod directory_lister;
pub mod http_server_response_info;
pub mod logging_network_change_observer;
pub mod net_log_heavily_redacted_allowlist;
pub mod net_module;
pub mod socket_bio_adapter;
pub mod stream_attempt;

#[cfg(test)]
mod directory_lister_tests;

#[cfg(test)]
mod socket_bio_adapter_tests;
pub mod upload_bytes_element_reader;
