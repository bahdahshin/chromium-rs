// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/wait_and_replace_sync_token_client.{h,cc}`.
//!
//! The sync token client of a video frame that generates its sync token with
//! the interface of a command buffer.

use gpu_command_buffer_client_s1::client_shared_image::RasterScopedAccess;
use gpu_command_buffer_client_s1::sync_token::{SyncToken, GL_SYNC_TOKEN_SIZE_CHROMIUM};
use gpu_command_buffer_s1::interface_base::InterfaceBase;
use media_base_s7::video_frame::SyncTokenClient;

/// Returns the token as the signed bytes that the interface takes.
fn to_signed(data: [u8; GL_SYNC_TOKEN_SIZE_CHROMIUM]) -> [i8; GL_SYNC_TOKEN_SIZE_CHROMIUM] {
    data.map(|byte| byte as i8)
}

/// Returns the signed bytes of the interface as the token's bytes.
fn to_unsigned(data: [i8; GL_SYNC_TOKEN_SIZE_CHROMIUM]) -> [u8; GL_SYNC_TOKEN_SIZE_CHROMIUM] {
    data.map(|byte| byte as u8)
}

/// A function that ends an access and returns the token of it, as
/// `GetSyncTokenCallback`.
pub type GetSyncTokenCallback = Box<dyn FnOnce() -> SyncToken>;

/// Generates and waits for sync tokens through an interface. See the module
/// documentation.
pub struct WaitAndReplaceSyncTokenClient<'a> {
    ib: &'a dyn InterfaceBase,
    sync_callback: Option<GetSyncTokenCallback>,
}

impl<'a> WaitAndReplaceSyncTokenClient<'a> {
    /// Creates a client that generates tokens with `ib`.
    pub fn new(ib: &'a dyn InterfaceBase) -> Self {
        Self {
            ib,
            sync_callback: None,
        }
    }

    /// Creates a client that ends `ri_access` to get the first token, then
    /// generates tokens with `ib`.
    ///
    /// # Panics
    ///
    /// Panics when the first token is generated, if `ri_access` is `None`, as
    /// the C++ CHECK in the callback does.
    pub fn with_raster_access(
        ib: &'a dyn InterfaceBase,
        ri_access: Option<RasterScopedAccess>,
    ) -> Self {
        Self::with_sync_callback(
            ib,
            Box::new(move || {
                let ri_access = ri_access.unwrap_or_else(|| panic!("CHECK(ri_access)"));
                ri_access.end_access()
            }),
        )
    }

    /// Creates a client that takes the first token from `sync_callback`, then
    /// generates tokens with `ib`.
    pub fn with_sync_callback(
        ib: &'a dyn InterfaceBase,
        sync_callback: GetSyncTokenCallback,
    ) -> Self {
        Self {
            ib,
            sync_callback: Some(sync_callback),
        }
    }
}

impl SyncTokenClient for WaitAndReplaceSyncTokenClient<'_> {
    fn generate_sync_token(&mut self, sync_token: &mut SyncToken) {
        if let Some(sync_callback) = self.sync_callback.take() {
            *sync_token = sync_callback();
            let mut tokens = [to_signed(sync_token.get_const_data())];
            self.ib.verify_sync_tokens_chromium(&mut tokens);
            // The C++ writes the verified bytes into the token as they are. A
            // result that `set_data` refuses keeps the token of the callback.
            let _ = sync_token.set_data(&to_unsigned(tokens[0]));
        } else {
            let mut data = to_signed(sync_token.get_const_data());
            self.ib.gen_sync_token_chromium(&mut data);
            let _ = sync_token.set_data(&to_unsigned(data));
        }
    }

    fn wait_sync_token(&mut self, sync_token: &SyncToken) {
        self.ib
            .wait_sync_token_chromium(&to_signed(sync_token.get_const_data()));
    }
}
