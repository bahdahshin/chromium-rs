// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `resource_sync_token_client.rs`, ported from
//! `media/gfx/resource_sync_token_client_unittest.cc`.
//!
//! The C++ test uses `viz::TestGLES2Interface`. Here the fake interface makes
//! its own tokens, with a counter for the release count.

use std::cell::{Cell, RefCell};

use chromium_mojom::gpu::ipc::common::constants::CommandBufferNamespace;
use gpu_command_buffer_client_s1::sync_token::{
    CommandBufferId, SyncToken, GL_SYNC_TOKEN_SIZE_CHROMIUM,
};
use gpu_command_buffer_s1::interface_base::InterfaceBase;
use media_base_s7::video_frame::SyncTokenClient;

use super::ResourceSyncTokenClient;

fn create_sync_token(value: u64) -> SyncToken {
    SyncToken::new(
        CommandBufferNamespace::GPU_IO,
        CommandBufferId::from_unsafe_value(value),
        0,
    )
}

/// Reads the sync token of GL bytes. Every token that a client passes must
/// parse.
fn read_sync_token(bytes: &[i8; GL_SYNC_TOKEN_SIZE_CHROMIUM]) -> SyncToken {
    let mut token = SyncToken::default();
    let unsigned = bytes.map(|byte| byte as u8);
    assert!(
        token.set_data(&unsigned),
        "the client passed a token that does not parse"
    );
    token
}

/// A GL interface that records the sync tokens it generates and waits on.
#[derive(Default)]
struct SyncTokenTestInterface {
    generated_tokens: RefCell<Vec<SyncToken>>,
    waited_tokens: RefCell<Vec<SyncToken>>,
    release_count: Cell<u64>,
}

impl InterfaceBase for SyncTokenTestInterface {
    fn gen_sync_token_chromium(&self, sync_token: &mut [i8; GL_SYNC_TOKEN_SIZE_CHROMIUM]) {
        let release_count = self.release_count.get() + 1;
        self.release_count.set(release_count);
        let token = SyncToken::new(
            CommandBufferNamespace::GPU_IO,
            CommandBufferId::from_unsafe_value(0x7e57),
            release_count,
        );
        *sync_token = token.get_const_data().map(|byte| byte as i8);
        self.generated_tokens.borrow_mut().push(token);
    }

    fn gen_unverified_sync_token_chromium(
        &self,
        _sync_token: &mut [i8; GL_SYNC_TOKEN_SIZE_CHROMIUM],
    ) {
        panic!("ResourceSyncTokenClient does not generate unverified tokens");
    }

    fn verify_sync_tokens_chromium(&self, _sync_tokens: &mut [[i8; GL_SYNC_TOKEN_SIZE_CHROMIUM]]) {
        panic!("ResourceSyncTokenClient does not verify tokens");
    }

    fn wait_sync_token_chromium(&self, sync_token: &[i8; GL_SYNC_TOKEN_SIZE_CHROMIUM]) {
        let token = read_sync_token(sync_token);
        self.waited_tokens.borrow_mut().push(token);
    }

    fn shallow_flush_chromium(&self) {
        panic!("ResourceSyncTokenClient does not flush");
    }
}

/// Test that no additional work is triggered when receiving a duplicated
/// sync token.
#[test]
fn duplicate_token() {
    let gl = SyncTokenTestInterface::default();
    let token = create_sync_token(0x1234);
    let mut client = ResourceSyncTokenClient::new(&gl, token, token);

    client.wait_sync_token(&token);

    assert!(gl.generated_tokens.borrow().is_empty());
    assert!(gl.waited_tokens.borrow().is_empty());

    let mut generated_token = SyncToken::default();
    client.generate_sync_token(&mut generated_token);

    assert_eq!(generated_token, token);
    assert!(gl.generated_tokens.borrow().is_empty());
    assert!(gl.waited_tokens.borrow().is_empty());
}

/// Test that no additional work is triggered when the token waited on matches
/// the original token.
#[test]
fn matches_original_token() {
    let gl = SyncTokenTestInterface::default();
    let original_token = create_sync_token(0xDEED);
    let token = create_sync_token(0x1234);
    let mut client = ResourceSyncTokenClient::new(&gl, original_token, token);

    client.wait_sync_token(&original_token);

    assert!(gl.generated_tokens.borrow().is_empty());
    assert!(gl.waited_tokens.borrow().is_empty());

    let mut generated_token = SyncToken::default();
    client.generate_sync_token(&mut generated_token);

    assert_eq!(generated_token, token);
    assert!(gl.generated_tokens.borrow().is_empty());
    assert!(gl.waited_tokens.borrow().is_empty());
}

/// Test that the appropriate waits and token generation happen when the token
/// waited upon is different than the original token.
#[test]
fn new_frame_token() {
    let gl = SyncTokenTestInterface::default();
    let original_token = create_sync_token(0xDEED);
    let token = create_sync_token(0x1234);
    let mut client = ResourceSyncTokenClient::new(&gl, original_token, token);

    let new_token = create_sync_token(0xBEED);
    client.wait_sync_token(&new_token);

    {
        let waited = gl.waited_tokens.borrow();
        assert_eq!(waited.len(), 2);
        assert_eq!(waited[0], new_token);
        assert_eq!(waited[1], token);
    }

    let mut generated_token = SyncToken::default();
    client.generate_sync_token(&mut generated_token);

    assert_ne!(generated_token, original_token);
    assert_ne!(generated_token, token);
    assert_ne!(generated_token, new_token);

    let generated = gl.generated_tokens.borrow();
    assert_eq!(generated.len(), 1);
    assert_eq!(generated[0], generated_token);
}
