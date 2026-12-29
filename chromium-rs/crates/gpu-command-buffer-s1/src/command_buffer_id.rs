// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/command_buffer_id.h`.
//!
//! The C++ type is `base::IdTypeU64<CommandBuffer>`. The type is defined in
//! `gpu-command-buffer-client-s1`, which the client code uses, so it is
//! re-exported here instead of being defined twice.

pub use gpu_command_buffer_client_s1::sync_token::CommandBufferId;
