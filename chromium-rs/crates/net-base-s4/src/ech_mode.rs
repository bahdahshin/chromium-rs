// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/ech_mode.h`.

/// How the client uses Encrypted Client Hello.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EchMode {
    /// ECH is explicitly disabled. The client does not attempt ECH and does not
    /// send GREASE ECH. The encrypted_client_hello extension is never sent, and
    /// the outer SNI is never modified.
    #[default]
    Disabled = 0,
    /// Best-effort ECH based on RFC 9849. The client attempts ECH when a
    /// configuration is available, and otherwise sends GREASE ECH. On a
    /// rejection, it falls back to the ClientHelloOuter handshake to retrieve
    /// the retry_configs. If no supported configuration is provided during the
    /// fallback, it retries with a GREASE ECH extension.
    ///
    /// The encrypted_client_hello extension is always sent. The outer SNI is not
    /// modified when GREASE ECH is sent.
    ///
    /// RFC 9849 Section 6.1.6 says the client SHOULD retry with ECH disabled
    /// when no supported retry_configs are provided. This implementation sends
    /// a GREASE ECH on the retry instead, to resist protocol ossification.
    Opportunistic = 1,
    /// ECH is strictly enforced. The connection is aborted if no valid
    /// configuration is available initially, or if the server rejects ECH and
    /// the client does not establish a new ECH connection after retrying with
    /// the retry_configs.
    ///
    /// The encrypted_client_hello extension is always sent. The outer SNI is
    /// always set to the public_name.
    Strict = 2,
}
