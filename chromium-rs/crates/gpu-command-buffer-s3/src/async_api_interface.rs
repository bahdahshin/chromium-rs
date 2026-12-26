// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/async_api_interface.h`, in `gpu`.
//!
//! The command parser interface. The C++ class has only pure virtual methods,
//! so it is a trait. Its constructor and virtual destructor are Rust's own.

use gpu_command_buffer_s1::constants::error::Error;

/// `gpu::AsyncAPIInterface`: de-multiplexes commands and their arguments.
pub trait AsyncAPIInterface {
    /// `BeginDecoding()`.
    fn begin_decoding(&mut self);

    /// `EndDecoding()`.
    fn end_decoding(&mut self);

    /// `DoCommands(num_commands, buffer, num_entries, entries_processed)`.
    ///
    /// Executes up to `num_commands` commands from `buffer`, which holds
    /// `num_entries` command buffer entries. If `entries_processed` is given, it
    /// is set to the number of entries processed.
    ///
    /// The C++ buffer is `const volatile void*`, shared memory that another
    /// process may write. Here it is a slice, so the caller must not write to
    /// the memory while this runs.
    fn do_commands(
        &mut self,
        num_commands: u32,
        buffer: &[u8],
        num_entries: i32,
        entries_processed: Option<&mut i32>,
    ) -> Error;

    /// `GetLogPrefix()`.
    fn get_log_prefix(&self) -> &str;
}
