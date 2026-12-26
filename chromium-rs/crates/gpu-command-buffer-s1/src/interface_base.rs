// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/interface_base.h`.
//!
//! The C++ header uses the GL types of `GLES2/gl2.h`. `GLbyte` is `i8`, and
//! `GLsizei` is `i32`. A sync token is an array of 24 bytes.

use gpu_command_buffer_client_s1::sync_token::GL_SYNC_TOKEN_SIZE_CHROMIUM;

/// `gpu::InterfaceBase`: the calls that every GL-like interface has. The
/// methods take `&self`, since the interfaces are shared.
pub trait InterfaceBase {
    /// `GenSyncTokenCHROMIUM(sync_token)`: writes a verified sync token.
    fn gen_sync_token_chromium(&self, sync_token: &mut [i8; GL_SYNC_TOKEN_SIZE_CHROMIUM]);

    /// `GenUnverifiedSyncTokenCHROMIUM(sync_token)`: writes a sync token that
    /// has not been verified.
    fn gen_unverified_sync_token_chromium(
        &self,
        sync_token: &mut [i8; GL_SYNC_TOKEN_SIZE_CHROMIUM],
    );

    /// `VerifySyncTokensCHROMIUM(sync_tokens, count)`. The C++ takes an array of
    /// pointers and a count. Here each token is one element, and the count is
    /// the length of the slice.
    fn verify_sync_tokens_chromium(&self, sync_tokens: &mut [[i8; GL_SYNC_TOKEN_SIZE_CHROMIUM]]);

    /// `WaitSyncTokenCHROMIUM(sync_token)`.
    fn wait_sync_token_chromium(&self, sync_token: &[i8; GL_SYNC_TOKEN_SIZE_CHROMIUM]);

    /// `ShallowFlushCHROMIUM()`.
    fn shallow_flush_chromium(&self);
}
