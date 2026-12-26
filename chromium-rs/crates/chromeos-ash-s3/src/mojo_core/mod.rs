// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of `chromeos/ash/components/mojo_proxy/mojo_core/`.
//!
//! The `core/` directory of the C++ is flattened: its files are modules of
//! this module. The `public/` directory keeps its layout.

pub mod atomic_flag;
pub mod embedder;
pub mod platform_handle_utils;
pub mod platform_shared_memory_mapping;
pub mod ports;
pub mod public;
