// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/tachyon_constants.h`.

/// The name of the application, as Tachyon knows it.
pub const TACHYON_APP_NAME: &str = "SchoolTools";

/// The URL that signs in to Tachyon with a GAIA token.
pub const SIGNIN_GAIA_URL: &str =
    "https://instantmessaging-pa.googleapis.com/v1/registration:signingaia";

/// The URL that sends a message.
pub const SEND_MESSAGE_URL: &str = "https://instantmessaging-pa.googleapis.com/v1/message:send";

/// The URL that receives messages.
pub const RECEIVE_MESSAGES_URL: &str =
    "https://instantmessaging-pa.googleapis.com/v1/messages:receive";

/// The OAuth header. `%s` is replaced by the access token.
pub const OAUTH_HEADER_TEMPLATE: &str = "Authorization: Bearer %s";
