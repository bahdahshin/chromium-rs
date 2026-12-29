// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/ipc`.
//!
//! `ipc_names.h`, `ipc_security.h` and `ipc_support.h` use Mojo named
//! channels and the Mojo core, which no crate has. Their functions are not
//! ported. See `lib.rs`.

pub mod update_service_internal_proxy_impl;
