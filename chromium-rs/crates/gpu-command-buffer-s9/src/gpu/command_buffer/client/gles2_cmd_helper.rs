// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/gles2_cmd_helper.h` and `.cc`.
//!
//! `GLES2CmdHelper` is `CommandBufferHelper` with the GLES2 commands added.
//! Those commands come from `gles2_cmd_helper_autogen.h`, which no crate has,
//! so they are not ported. What is here is the part that the header and the
//! source file define: the class is the base helper, and its constructor is
//! `CommandBufferHelper::new`.

pub use gpu_command_buffer_s2::cmd_buffer_helper::CommandBufferHelper;

/// `gles2::GLES2CmdHelper`. Without the auto-generated commands, it is the
/// base helper. `GLES2CmdHelper::new(command_buffer)` is the C++ constructor.
pub type GLES2CmdHelper = CommandBufferHelper;
