// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_auth_scheme.h`: the names of the auth schemes.

/// `kBasicAuthScheme`.
pub const BASIC_AUTH_SCHEME: &str = "basic";
/// `kDigestAuthScheme`.
pub const DIGEST_AUTH_SCHEME: &str = "digest";
/// `kNtlmAuthScheme`.
pub const NTLM_AUTH_SCHEME: &str = "ntlm";
/// `kNegotiateAuthScheme`.
pub const NEGOTIATE_AUTH_SCHEME: &str = "negotiate";
/// `kSpdyProxyAuthScheme`.
pub const SPDY_PROXY_AUTH_SCHEME: &str = "spdyproxy";
/// `kMockAuthScheme`.
pub const MOCK_AUTH_SCHEME: &str = "mock";
