// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/tachyon_authed_client.h`.
//!
//! This file is an interface only. The implementation is not in this crate.

use crate::request_data_wrapper::RequestDataWrapper;

/// `google::protobuf::MessageLite`, as far as the client needs it: the message
/// can be serialized. Every generated message of `chromium_proto` has it.
pub trait MessageLite {
    /// `SerializeAsString()`: the binary encoding of the message.
    fn serialize_as_string(&self) -> Vec<u8>;
}

impl<T: chromium_proto::wire::Message> MessageLite for T {
    fn serialize_as_string(&self) -> Vec<u8> {
        self.encode()
    }
}

/// `ash::babelorca::TachyonAuthedClient`. `R` is the response type of the
/// request, see [`RequestDataWrapper`].
pub trait TachyonAuthedClient<R> {
    /// Starts a request whose body is the serialization of `request_proto`.
    fn start_authed_request(
        &mut self,
        request_data: Box<RequestDataWrapper<R>>,
        request_proto: Box<dyn MessageLite>,
    );

    /// Starts a request whose body is `request_string`, which is already
    /// serialized.
    fn start_authed_request_string(
        &mut self,
        request_data: Box<RequestDataWrapper<R>>,
        request_string: Vec<u8>,
    );
}
