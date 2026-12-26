// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/c/system/`.
//! The `types.h`, `macros.h` and `data_pipe.h` headers are in another crate.

pub mod buffer;
pub mod invitation;
pub mod message_pipe;
pub mod platform_handle;
pub mod quota;
pub mod trap;
