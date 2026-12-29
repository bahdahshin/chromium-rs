// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/enterprise/encryption/`, for the files that the
//! crate has. The other files of the directory are in `services-network-s1`
//! and `services-network-s2`.

pub mod encrypted_backend_file_operations;
pub mod encrypted_backend_file_operations_factory;
pub mod encrypted_cache_file;
pub mod os_crypt_cache_encryption_delegate;
