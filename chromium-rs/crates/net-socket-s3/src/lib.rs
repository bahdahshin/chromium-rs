// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these files of Chromium's `net/`:
//!
//! - `net/base/upload_bytes_element_reader.h` and `.cc`
//! - `net/base/module/net_module.h` and `.cc`
//! - `net/base/address_map_cache_linux.h` and `.cc`
//! - `net/server/http_server_response_info.h` and `.cc`
//!
//! ## State
//!
//! This crate has not been accepted, because its larger files are not ported,
//! and no reviewer has compared it with the C++ yet.
//!
//! ## Not ported
//!
//! - `AddressMapCacheLinux::GetAddressMapCacheLinux` (the trait has no such method)
//! - `net/socket/socket_bio_adapter.h` and `.cc`
//! - `net/socket/stream_attempt.h` and `.cc`
//! - `net/log/net_log_heavily_redacted_allowlist.h`
//! - `net/base/directory_lister.h` and `.cc`
//! - `net/base/logging_network_change_observer.h` and `.cc`
//!
//! ## Tests not ported
//!
//! - `net/base/directory_lister_unittest.cc`
//! - `net/socket/socket_bio_adapter_unittest.cc`
//!
//! ## Differences from the C++
//!
//! - `UploadBytesElementReader` takes the length of the read from the length of
//!   the slice it is given, not from a separate `buf_length` argument.
//! - `NetModule` keeps its resource provider per thread.
//! - Resources are `Rc<[u8]>` in place of `scoped_refptr<RefCountedMemory>`.
//! - Header names and values, and the serialized response, are bytes.

pub mod address_map_cache_linux;
pub mod http_server_response_info;
pub mod net_module;
pub mod upload_bytes_element_reader;
