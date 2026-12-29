// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/ports/user_data.h`.

/// `mojo_legacy::core::ports::UserData`: data attached to a port. It is
/// reference counted across threads, so the trait object is shared with
/// `Arc<dyn UserData>`.
pub trait UserData: Send + Sync {}
