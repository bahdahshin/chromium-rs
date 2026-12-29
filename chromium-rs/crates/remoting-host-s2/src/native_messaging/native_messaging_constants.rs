// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/native_messaging/native_messaging_constants.{h,cc}`.

/// ID used to identify the current message. It is included in the response if
/// the sender includes it (`kMessageId`).
pub const MESSAGE_ID: &str = "id";

/// The type of the message received. The type is used to retrieve and validate
/// the message payload (`kMessageType`).
pub const MESSAGE_TYPE: &str = "type";

/// Initial message sent from the client to the host to request the host's
/// version and supported features. It has no parameters (`kHelloMessage`).
pub const HELLO_MESSAGE: &str = "hello";

/// Hello response parameter: the host version (`kHostVersion`).
pub const HOST_VERSION: &str = "version";

/// Hello response parameter: the supported features (`kSupportedFeatures`).
pub const SUPPORTED_FEATURES: &str = "supportedFeatures";

/// Response sent back to the client after the Hello message has been handled
/// (`kHelloResponse`).
pub const HELLO_RESPONSE: &str = "helloResponse";
